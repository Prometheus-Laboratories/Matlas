//! A terrain graph as it is written: a readable JSON document.
//!
//! ```json
//! {
//!   "format": "massif.terrain-graph",
//!   "version": 2,
//!   "terrain": { "size": 8192, "seed": 1337 },
//!   "nodes": {
//!     "hills":  { "type": "noise.fbm", "params": { "scale": 1200, "height": 180, "base": 50 } },
//!     "relief": { "type": "adjust.levels", "inputs": { "in": "hills" }, "params": { "gamma": 1.6 } },
//!     "out":    { "type": "output.map", "inputs": { "height": "relief" } }
//!   }
//! }
//! ```
//!
//! Nodes are keyed by their id, which never changes once the node exists
//! (renaming a node changes its `name`, what the editor shows); an input
//! names the node it comes from and, after a dot, which of its outputs (the
//! first when left out). Parameters left out take their defaults. The
//! editor's layout is kept apart, under `ui` (where nodes sit), `frames`
//! and `editor` (the rest, as the editor writes it): moving a node, a frame
//! or a colour never makes anything again. [`crate::registry`] says what
//! every type of node takes.
//!
//! Version 3 adds composite nodes ([`Component`]): a graph of its own, with
//! inputs, outputs and settings exposed, that a node of type
//! `project:<name>` (one of the document's `components`) or `massif:<name>`
//! (one shipped with Massif, see [`crate::components`]) runs as one node and
//! that the editor opens. Inside a component, `in.<name>` is its input
//! `<name>`. [`crate::lower`] unfolds them into plain nodes before compiling.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What the `format` field says.
pub const FORMAT: &str = "massif.terrain-graph";
/// The version of the format this crate writes. 4: a Forest's species
/// without choices grow as their species says, at the game's sizes in a new
/// map; those of before are written `oak@grand`. 5: a new Forest grows
/// on soil only; those of before grow on any ground (`grows_on: "any"`).
pub const VERSION: u32 = 6;

fn format_name() -> String {
    FORMAT.to_owned()
}

fn version() -> u32 {
    VERSION
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Graph {
    #[serde(default = "format_name")]
    pub format: String,
    #[serde(default = "version")]
    pub version: u32,
    #[serde(default)]
    pub terrain: Terrain,
    #[serde(default)]
    pub nodes: BTreeMap<String, Node>,
    /// Where nodes sit in the editor, by node.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub ui: BTreeMap<String, NodeUi>,
    /// Frames gathering nodes under a title, by id; never read to evaluate.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub frames: BTreeMap<String, Frame>,
    /// The composite nodes this document defines, by type
    /// (`project:<name>`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub components: BTreeMap<String, Component>,
    /// The rest of the editor's layout (frames, points on wires, the
    /// view…), as the editor writes it; never read to evaluate the graph.
    #[serde(default, skip_serializing_if = "serde_json::Value::is_null")]
    pub editor: serde_json::Value,
}

impl Default for Graph {
    fn default() -> Self {
        Self { format: format_name(), version: VERSION, terrain: Terrain::default(), nodes: BTreeMap::new(), ui: BTreeMap::new(), frames: BTreeMap::new(), components: BTreeMap::new(), editor: serde_json::Value::Null }
    }
}

/// What the whole graph shares.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Terrain {
    /// The terrain's own scale: the side of its square, in blocks, what
    /// every length the nodes take is measured against (left out: 4,096).
    /// The map never sets it: Apply stretches the terrain over the map,
    /// the same relief whatever the map's size, with more or less detail a
    /// block (or lays it a block a block, see `at_scale`).
    #[serde(default = "Terrain::default_size", skip_serializing_if = "Terrain::is_default_size")]
    pub size: u32,
    /// Apply lays the terrain at its own scale, a block of the map a block
    /// of the terrain, around the map's middle, rather than stretched over
    /// the map.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub at_scale: bool,
    /// The seed all the graph's randomness starts from.
    #[serde(default)]
    pub seed: u64,
    /// The sea level, in blocks (left out: the world's).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sea_level: Option<f32>,
    /// Whether the graph has a sea: water up to the sea level wherever the
    /// ground lies lower. Without one the map takes no water but the
    /// graph's own (its Map Output's Water), and nothing in the graph is
    /// under the sea. Graphs saved before the setting keep theirs; a new
    /// graph starts without (see [`Terrain::dry`]).
    #[serde(default = "Terrain::yes", skip_serializing_if = "Terrain::is_yes")]
    pub sea: bool,
}

impl Default for Terrain {
    fn default() -> Self {
        Self { size: Self::DEFAULT_SIZE, at_scale: false, seed: 0, sea_level: None, sea: true }
    }
}

/// The sea level a graph without a sea gives its nodes: the world's floor,
/// so that no ground is under it.
pub const NO_SEA: f32 = -64.0;

impl Terrain {
    /// The terrain's own size a graph takes unless given another.
    pub const DEFAULT_SIZE: u32 = 4096;

    /// A new graph's settings: no sea.
    pub fn dry() -> Self {
        Self { sea: false, ..Self::default() }
    }

    /// The sea level the graph's nodes and Apply take: its own, else the
    /// world's `world`; [`NO_SEA`] without a sea.
    pub fn sea_in(&self, world: f32) -> f32 {
        if self.sea { self.sea_level.unwrap_or(world) } else { NO_SEA }
    }

    fn yes() -> bool {
        true
    }

    fn is_yes(b: &bool) -> bool {
        *b
    }

    fn default_size() -> u32 {
        Self::DEFAULT_SIZE
    }

    fn is_default_size(size: &u32) -> bool {
        *size == Self::DEFAULT_SIZE
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Node {
    /// The type of node, as `family.name` (see the registry).
    #[serde(rename = "type")]
    pub kind: String,
    /// Each input, by name: the node it comes from, as `node` or `node.output`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub inputs: BTreeMap<String, String>,
    /// Settings by name; those left out take their defaults.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, serde_json::Value>,
    /// A note for whoever reads the graph.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// What the editor calls it (its type's label when left out); free to
    /// change, unlike its id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Left out of the graph: what it feeds takes its first input instead
    /// (the first of the same type as its output).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bypass: bool,
}

impl Node {
    pub fn new(kind: &str) -> Self {
        Self { kind: kind.to_owned(), inputs: BTreeMap::new(), params: BTreeMap::new(), note: None, name: None, bypass: false }
    }

    /// Whether its type is a composite (`project:…` or `massif:…`) rather
    /// than a node of the registry (`family.name`).
    pub fn is_component(&self) -> bool {
        is_component_type(&self.kind)
    }

    /// With a setting.
    pub fn with(mut self, param: &str, value: impl Into<serde_json::Value>) -> Self {
        self.params.insert(param.to_owned(), value.into());
        self
    }

    /// With an input coming from `source` (`node` or `node.output`).
    pub fn input(mut self, input: &str, source: &str) -> Self {
        self.inputs.insert(input.to_owned(), source.to_owned());
        self
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NodeUi {
    pub pos: [f32; 2],
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub collapsed: bool,
}

/// A frame around nodes in the editor: a title, a colour, a note, the
/// nodes it holds, the frame it sits in. Frames nest.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Frame {
    pub title: String,
    /// `#rrggbb`, or the neutral grey when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// The frame it sits in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// The nodes it holds (moved with it).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<String>,
    /// In graph units: x, y, width, height. With Shrink on (`fixed` false)
    /// the frame fits what it holds and this places only an empty one.
    #[serde(default)]
    pub rect: [f32; 4],
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub collapsed: bool,
    /// Shrink turned off: the frame keeps `rect`'s size (grown round what
    /// it holds) instead of fitting what it holds, as Blender's frames.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fixed: bool,
}

/// A composite node: a graph of its own that runs as one node, with
/// inputs, outputs and settings exposed. It opens in the editor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Component {
    /// Its version: a graph names a later one `project:name@N`; a released
    /// version keeps its results, as nodes' do.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub version: u16,
    /// What the library and the node show.
    pub label: String,
    /// Where the library shows it (`Shapes`, `Erosion`…).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub category: String,
    /// One sentence on what it makes.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub summary: String,
    /// Kept out of the library (a shipped composite another supersedes):
    /// graphs using it still load and work.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    /// A copy of a Workshop composite: where it came from,
    /// `workshop:<package id>/<name>@<its version there>`, so that it
    /// follows the package's later versions; empty for the graph's own.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<PortDecl>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outputs: Vec<OutputDecl>,
    /// The settings a node of this type shows, each driving settings of
    /// the nodes inside.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exposed: Vec<Exposed>,
    #[serde(default)]
    pub nodes: BTreeMap<String, Node>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub ui: BTreeMap<String, NodeUi>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub frames: BTreeMap<String, Frame>,
}

impl Default for Component {
    fn default() -> Self {
        Self { version: 1, label: String::new(), category: String::new(), summary: String::new(), hidden: false, source: String::new(), inputs: Vec::new(), outputs: Vec::new(), exposed: Vec::new(), nodes: BTreeMap::new(), ui: BTreeMap::new(), frames: BTreeMap::new() }
    }
}

fn one() -> u16 {
    1
}

fn is_one(v: &u16) -> bool {
    *v == 1
}

/// An input of a component: inside, `in.<name>`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PortDecl {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    /// What it carries: a socket type's id (`height`, `mask`, `points`…).
    #[serde(rename = "type")]
    pub kind: String,
    /// It can be left unconnected (what reads it then reads nothing).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub optional: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub help: String,
}

/// An output of a component: the output of a node inside it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutputDecl {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    /// `node` or `node.output`, inside the component.
    pub from: String,
}

/// A setting a component shows, standing for settings of the nodes
/// inside (`targets`, each `node.setting`, all of one kind). Its range,
/// unit and default may narrow theirs; left out, the first target's.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Exposed {
    /// Its name, as the node's `params` write it.
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub help: String,
    pub targets: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    /// The range the slider shows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub soft: Option<[f64; 2]>,
    /// A unit's id (`blocks`, `degrees`, `percent`…).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    /// How the panel shows it: `slider`, `field`, `switch`, `choice`…
    /// (left out: as its first target's setting).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control: Option<String>,
    /// The group it shows under.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub category: String,
    /// Folded away until asked for.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub advanced: bool,
}

/// Whether a node type names a composite: `project:<name>` or
/// `massif:<name>` (with `@N` for a later version).
/// The Forests of `nodes` made before species had their Scale: each
/// built-in species the tree generator grows, named without choices (or
/// left at the Forest's default), is written at grand sizes, as it grew.
fn grand_forests(nodes: &mut BTreeMap<String, Node>) {
    let Some(spec) = crate::registry::latest("points.forest") else { return };
    for n in nodes.values_mut().filter(|n| n.kind == "points.forest" || n.kind.starts_with("points.forest@")) {
        for p in spec.params.iter().filter(|p| p.name.starts_with("species.")) {
            let crate::registry::ParamKind::Text { default } = p.kind else { continue };
            let key = n.params.get(p.name).and_then(|v| v.as_str()).unwrap_or(default).to_owned();
            let grown = massif_core::species::find(&[], &key).is_some_and(|s| s.is_grown() && massif_core::species::is_builtin(&s.id));
            if !key.contains('@') && grown {
                n.params.insert(p.name.to_owned(), format!("{}@grand", key.trim()).into());
            }
        }
    }
}

/// The Forests of a graph of before version 5 keep growing on any ground,
/// as they did then.
/// `source` (`node` or `node.output`) with the output's current name, if
/// the node's type renamed it since.
fn current_source(nodes: &BTreeMap<String, Node>, source: &str) -> Option<String> {
    let (node, port) = source.split_once('.')?;
    let spec = crate::registry::spec(&nodes.get(node)?.kind)?;
    let now = spec.current_output(port);
    (now != port).then(|| format!("{node}.{now}"))
}

/// Links and a component's outputs that name an output renamed since
/// (Thermal erosion's Talus, now Scree) name it as it is now.
fn renamed_outputs(nodes: &mut BTreeMap<String, Node>, outputs: Option<&mut Vec<OutputDecl>>) {
    let mut moved: Vec<(String, String, String)> = Vec::new();
    for (id, n) in nodes.iter() {
        for (input, source) in &n.inputs {
            if let Some(now) = current_source(nodes, source) {
                moved.push((id.clone(), input.clone(), now));
            }
        }
    }
    for (id, input, now) in moved {
        if let Some(n) = nodes.get_mut(&id) {
            n.inputs.insert(input, now);
        }
    }
    for o in outputs.into_iter().flatten() {
        if let Some(now) = current_source(nodes, &o.from) {
            o.from = now;
        }
    }
}

fn any_ground_forests(nodes: &mut BTreeMap<String, Node>) {
    for n in nodes.values_mut().filter(|n| n.kind == "points.forest" || n.kind.starts_with("points.forest@")) {
        n.params.entry("grows_on".to_owned()).or_insert_with(|| "any".into());
    }
}

pub fn is_component_type(kind: &str) -> bool {
    kind.starts_with("project:") || kind.starts_with("massif:")
}

/// The name inside a component that stands for its inputs: `in.<name>`.
pub const INPUTS: &str = "in";

/// An output of a node, as an input names it: `node` or `node.output`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source<'a> {
    pub node: &'a str,
    pub output: Option<&'a str>,
}

impl<'a> Source<'a> {
    pub fn parse(s: &'a str) -> Self {
        match s.split_once('.') {
            Some((node, output)) => Self { node, output: Some(output) },
            None => Self { node: s, output: None },
        }
    }
}

/// Whether `id` can name a node: letters, digits, `_` and `-`.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 200 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

impl Graph {
    /// A fingerprint of what the graph makes: its nodes, settings, wires
    /// and composites, without where they sit, the frames, the names and
    /// notes the editor shows. Moving a node leaves it as it was.
    pub fn content_hash(&self) -> u64 {
        let mut g = self.clone();
        g.ui.clear();
        g.frames.clear();
        g.editor = serde_json::Value::Null;
        for n in g.nodes.values_mut() {
            n.name = None;
            n.note = None;
        }
        for c in g.components.values_mut() {
            c.ui.clear();
            c.frames.clear();
            for n in c.nodes.values_mut() {
                n.name = None;
                n.note = None;
            }
        }
        crate::util::hash_str(&serde_json::to_string(&g).unwrap_or_default())
    }

    /// Whether `other` makes the same terrain: the same nodes and terrain
    /// settings, whatever the editor's layout.
    pub fn same_terrain(&self, other: &Graph) -> bool {
        self.terrain == other.terrain && self.nodes == other.nodes
    }

    /// The graph `text` writes, brought up to this version (see
    /// [`Graph::upgrade`]).
    pub fn from_json(text: &str) -> Result<Self, serde_json::Error> {
        let mut g: Graph = serde_json::from_str(text)?;
        g.upgrade();
        Ok(g)
    }

    /// Brings a graph of an earlier version up to this one, losing
    /// nothing: version 2's frames, which the editor kept under `editor`,
    /// become the graph's own, holding the nodes that sit inside them;
    /// version 3's Forests keep the grand trees their built-in species grew
    /// then (`oak` becomes `oak@grand`). A graph of a later version is left
    /// as it is (and not built).
    pub fn upgrade(&mut self) {
        // Whatever the version: outputs are renamed within one.
        renamed_outputs(&mut self.nodes, None);
        for c in self.components.values_mut() {
            renamed_outputs(&mut c.nodes, Some(&mut c.outputs));
        }
        if self.version >= VERSION {
            return;
        }
        if self.version < 6 {
            // Heights were blocks of the world: the Map Output keeps them so.
            for n in self.nodes.values_mut().chain(self.components.values_mut().flat_map(|c| c.nodes.values_mut())) {
                if n.kind == "output.map" && !n.params.contains_key("heights") {
                    n.params.insert("heights".to_owned(), serde_json::Value::from("range"));
                }
            }
        }
        if self.version < 4 {
            grand_forests(&mut self.nodes);
            for c in self.components.values_mut() {
                grand_forests(&mut c.nodes);
            }
        }
        any_ground_forests(&mut self.nodes);
        for c in self.components.values_mut() {
            any_ground_forests(&mut c.nodes);
        }
        if self.version >= 3 {
            self.version = VERSION;
            return;
        }
        if self.frames.is_empty()
            && let Some(list) = self.editor.get("frames").and_then(|f| f.as_array())
        {
            for (k, f) in list.iter().enumerate() {
                let rect: [f32; 4] = f.get("rect").and_then(|r| serde_json::from_value(r.clone()).ok()).unwrap_or_default();
                let color = f.get("color").and_then(|c| serde_json::from_value::<[u8; 3]>(c.clone()).ok()).map(|[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}"));
                let inside = |p: [f32; 2]| p[0] >= rect[0] && p[1] >= rect[1] && p[0] <= rect[0] + rect[2] && p[1] <= rect[1] + rect[3];
                let members = self.ui.iter().filter(|(_, u)| inside(u.pos)).map(|(id, _)| id.clone()).collect();
                let title = f.get("title").and_then(|t| t.as_str()).unwrap_or_default().to_owned();
                self.frames.insert(format!("frame_{}", k + 1), Frame { title, color, members, rect, ..Frame::default() });
            }
        }
        self.version = VERSION;
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("graphs serialise")
    }

    /// Adds a node under a fresh name made from its type (`fbm`, `fbm_2`…),
    /// and gives the name.
    pub fn add(&mut self, node: Node) -> String {
        let stem = node.kind.rsplit('.').next().unwrap_or("node").replace(|c: char| !(c.is_ascii_alphanumeric() || c == '_'), "_");
        let mut id = stem.clone();
        let mut k = 2;
        while self.nodes.contains_key(&id) {
            id = format!("{stem}_{k}");
            k += 1;
        }
        self.nodes.insert(id.clone(), node);
        id
    }

    /// Feeds `to`'s input `input` from `source` (`node` or `node.output`).
    pub fn link(&mut self, source: &str, to: &str, input: &str) {
        if let Some(n) = self.nodes.get_mut(to) {
            n.inputs.insert(input.to_owned(), source.to_owned());
        }
    }

    /// Sets a setting of a node.
    pub fn set(&mut self, node: &str, param: &str, value: impl Into<serde_json::Value>) {
        if let Some(n) = self.nodes.get_mut(node) {
            n.params.insert(param.to_owned(), value.into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A graph saved before the Sea setting keeps its sea, at its level or
    /// the world's; a new graph starts without one, which it keeps once
    /// saved, and its nodes see no ground under a sea.
    #[test]
    fn old_graphs_keep_their_sea_and_new_ones_start_dry() {
        let old = Graph::from_json(r#"{ "nodes": {} }"#).unwrap();
        assert!(old.terrain.sea);
        assert_eq!(old.terrain.sea_in(62.0), 62.0);
        let set = Graph::from_json(r#"{ "terrain": { "sea_level": 40 }, "nodes": {} }"#).unwrap();
        assert_eq!(set.terrain.sea_in(62.0), 40.0);
        let new = Graph { terrain: Terrain::dry(), ..Graph::default() };
        let json = serde_json::to_string(&new).unwrap();
        assert!(json.contains(r#""sea":false"#), "{json}");
        let back = Graph::from_json(&json).unwrap();
        assert!(!back.terrain.sea);
        assert_eq!(back.terrain.sea_in(62.0), NO_SEA);
        assert!(!serde_json::to_string(&old).unwrap().contains(r#""sea""#), "a graph with a sea is saved as before");
        let space = crate::compile::compile_in(&back, crate::space::Space::new(1024), 256, std::sync::Arc::new(crate::kernel::NoEnv)).0.space;
        assert!(!space.has_sea());
        let space = crate::compile::compile_in(&old, crate::space::Space::new(1024), 256, std::sync::Arc::new(crate::kernel::NoEnv)).0.space;
        assert!(space.has_sea() && space.sea_level == 62.0);
    }

    /// Thermal erosion's Talus is Scree: a graph naming the old output
    /// reads it, and is rewritten with the new name, in its components too.
    #[test]
    fn renamed_outputs_still_read() {
        let mut g = Graph::from_json(r#"{ "version": 5, "nodes": {
            "t": { "type": "erosion.thermal" },
            "m": { "type": "adjust.blur", "inputs": { "in": "t.talus" } } },
          "components": { "project:x": { "label": "X", "outputs": [{ "name": "talus", "label": "Talus", "from": "t.talus" }], "nodes": { "t": { "type": "erosion.thermal" } } } } }"#).unwrap();
        assert_eq!(g.nodes["m"].inputs["in"], "t.scree");
        assert_eq!(g.components["project:x"].outputs[0].from, "t.scree");
        assert_eq!(crate::registry::spec("erosion.thermal").unwrap().output("talus"), Some(1));
        g.upgrade();
        assert_eq!(g.nodes["m"].inputs["in"], "t.scree");
    }

    #[test]
    fn reads_and_writes() {
        let text = r#"{
            "nodes": {
                "hills": { "type": "noise.fbm", "params": { "scale": 1200 } },
                "out": { "type": "output.map", "inputs": { "height": "hills.height" } }
            }
        }"#;
        let g = Graph::from_json(text).unwrap();
        assert_eq!(g.format, FORMAT);
        assert_eq!(g.version, VERSION);
        assert_eq!(g.nodes["out"].inputs["height"], "hills.height");
        let again = Graph::from_json(&g.to_json()).unwrap();
        assert_eq!(g, again);
        // A misspelt field is an error, not silently dropped.
        assert!(Graph::from_json(r#"{ "nodes": { "a": { "type": "noise.fbm", "param": {} } } }"#).is_err());
        assert!(Graph::from_json(r#"{ "nodes": {}, "editr": {} }"#).is_err());
        // Nothing written for an editor's layout that is not there.
        assert!(!g.to_json().contains("editor"));
    }

    #[test]
    fn keeps_the_editors_layout() {
        let text = r##"{
            "nodes": { "hills": { "type": "noise.fbm" } },
            "ui": { "hills": { "pos": [10, 20] } },
            "editor": { "frames": [{ "title": "Coast", "rect": [0, 0, 300, 200], "color": "#3a6ea5" }], "reroutes": { "out.height": [[5, 5]] } }
        }"##;
        let g = Graph::from_json(text).unwrap();
        assert_eq!(g.editor["frames"][0]["title"], "Coast");
        let again = Graph::from_json(&g.to_json()).unwrap();
        assert_eq!(g, again);
        let mut moved = g.clone();
        moved.editor["frames"][0]["rect"][0] = 40.into();
        moved.ui.get_mut("hills").unwrap().pos = [0.0, 0.0];
        assert!(moved.same_terrain(&g) && moved != g);
        moved.set("hills", "scale", 900);
        assert!(!moved.same_terrain(&g));
    }

    #[test]
    fn a_forest_of_version_3_keeps_its_grand_trees() {
        let text = r#"{ "version": 3, "nodes": {
            "f": { "type": "points.forest", "params": { "species.2": "Dead tree", "species.3": "big_oaks", "species.4": "my_fir" } },
            "g": { "type": "points.forest", "params": { "species.1": "spruce@game", "species.2": "none" } } },
            "components": { "wood": { "label": "Wood", "nodes": { "f": { "type": "points.forest" } } } } }"#;
        let g = Graph::from_json(text).unwrap();
        assert_eq!(g.version, VERSION);
        let f = &g.nodes["f"].params;
        // The default oak written out, grand; the tree pack's and the map's
        // own as they were.
        assert_eq!((f["species.1"].as_str(), f["species.2"].as_str(), f["species.3"].as_str(), f["species.4"].as_str()), (Some("oak@grand"), Some("Dead tree@grand"), Some("big_oaks"), Some("my_fir")));
        let g2 = &g.nodes["g"].params;
        assert_eq!((g2["species.1"].as_str(), g2["species.2"].as_str(), g2["species.3"].as_str()), (Some("spruce@game"), Some("none"), Some("birch@grand")));
        assert_eq!(g.components["wood"].nodes["f"].params["species.2"].as_str(), Some("spruce@grand"));
        // Read again: as it is.
        assert_eq!(Graph::from_json(&g.to_json()).unwrap(), g);
        // A graph of this version: bare ids, the species' own choices.
        let new = Graph::from_json(r#"{ "nodes": { "f": { "type": "points.forest" } } }"#).unwrap();
        assert!(new.nodes["f"].params.is_empty());
    }

    #[test]
    fn version_2_comes_up_to_3() {
        let text = r#"{ "version": 2,
            "nodes": { "a": { "type": "noise.fbm" }, "b": { "type": "noise.fbm" } },
            "ui": { "a": { "pos": [10, 10] }, "b": { "pos": [500, 10] } },
            "editor": { "frames": [{ "title": "Base", "rect": [0, 0, 100, 100], "color": [52, 122, 82] }] } }"#;
        let g = Graph::from_json(text).unwrap();
        assert_eq!(g.version, VERSION);
        let f = &g.frames["frame_1"];
        assert_eq!((f.title.as_str(), f.color.as_deref(), f.members.as_slice()), ("Base", Some("#347a52"), &["a".to_owned()][..]));
        // A later version is left alone.
        let later = Graph::from_json(r#"{ "version": 9, "nodes": {} }"#).unwrap();
        assert_eq!(later.version, 9);
    }

    #[test]
    fn names_nodes() {
        let mut g = Graph::default();
        assert_eq!(g.add(Node::new("noise.fbm")), "fbm");
        assert_eq!(g.add(Node::new("noise.fbm")), "fbm_2");
        assert_eq!(Source::parse("fbm_2.flow"), Source { node: "fbm_2", output: Some("flow") });
        assert!(valid_id("fbm_2") && !valid_id("a.b") && !valid_id(""));
    }
}
