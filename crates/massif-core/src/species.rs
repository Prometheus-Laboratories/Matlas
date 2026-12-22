//! Species of trees: the one list every tool picks its trees from — the
//! Forest node's species, Edit ▸ Populate, vegetation groups, the Packs
//! panel, the WorldPainter import and scripts.
//!
//! The built-in species are the tree generator's ten kinds (Oak, Spruce…,
//! by the ids the Forest node always wrote: `oak`, `spruce`…) and the tree
//! pack's sixteen (`tall_spruces`, `big_oaks`…). A map keeps its own in its
//! registry ([`Registry::species`]): the user's, made in Objects ▸ Grow
//! trees, and built-in ones edited there, under the same id. A species is
//! found by its id or by an older name (`Big oaks`, `Dead tree`), so that
//! maps, graphs, groups and scripts of before keep their trees.
//!
//! Every tree grown from a species carries its [`Origin`]: saving a species
//! grows every tree of the map made from it again ([`regrow`]), whatever
//! made it.
//!
//! A species the generator grows makes two choices (see
//! [`crate::treegen::TreeParams`]): its Blocks, Survival (logs and leaves)
//! or Detailed, and its Scale, the game's sizes or grand ones. The built-in
//! species grow at the game's sizes in a new map. A map of before 1.5.1
//! keeps its grand trees: [`migrate`] keeps the built-in species in it as
//! they were.

use crate::objects::{ObjectDef, ObjectLayerDef};
use crate::registry::Registry;
use crate::treegen::{TreeParams, TreePreset, TreeScale};
use crate::treepack::{TreeKind, VARIANTS};
use serde::{Deserialize, Serialize};

/// A species of tree.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Species {
    /// What graphs, groups and scripts name it by: lower case, words joined
    /// by `_`.
    pub id: String,
    pub name: String,
    pub recipe: Recipe,
}

/// How a species' trees are made.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Recipe {
    /// By the tree generator, from these settings.
    Grown(TreeParams),
    /// By the tree pack: always the same trees, not edited.
    Pack(TreeKind),
}

/// Where a tree comes from: its species, and what makes it again.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Origin {
    pub species: String,
    /// Its variant among the species' (each its own seed or shape).
    pub variant: u16,
    /// Its height against its species' (the Forest's sizes).
    #[serde(default = "one")]
    pub scale: f32,
    /// Made smaller afterwards for Tree sizes (0.4 a bush, 0.66 a small
    /// tree), 1 when not.
    #[serde(default = "one")]
    pub shrink: f32,
    pub seed: u64,
}

fn one() -> f32 {
    1.0
}

/// The id of a name: lower case, words joined by `_` (`Big oaks` →
/// `big_oaks`).
pub fn id_of(name: &str) -> String {
    let mut out = String::new();
    for w in name.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()) {
        if !out.is_empty() {
            out.push('_');
        }
        out.push_str(&w.to_ascii_lowercase());
    }
    out
}

/// The id of a generator preset, as the Forest node writes it.
pub fn preset_id(p: TreePreset) -> &'static str {
    match p {
        TreePreset::Oak => "oak",
        TreePreset::Spruce => "spruce",
        TreePreset::Birch => "birch",
        TreePreset::Cherry => "cherry",
        TreePreset::Palm => "palm",
        TreePreset::Willow => "willow",
        TreePreset::Acacia => "acacia",
        TreePreset::Dead => "dead",
        TreePreset::GiantSequoia => "giant_sequoia",
        TreePreset::GreatOak => "great_oak",
        TreePreset::Pine => "pine",
        TreePreset::Fir => "fir",
        TreePreset::Poplar => "poplar",
        TreePreset::Beech => "beech",
        TreePreset::Bush => "bush",
    }
}

/// The id of a tree pack kind.
pub fn kind_id(k: TreeKind) -> String {
    id_of(k.name())
}

/// The built-in species: the generator's ten, at the game's sizes, then
/// the tree pack's sixteen.
pub fn builtin() -> Vec<Species> {
    let grown = TreePreset::ALL.iter().map(|&p| grown_preset(p, TreeScale::Game));
    let pack = TreeKind::ALL.iter().map(|&k| Species { id: kind_id(k), name: k.name().to_owned(), recipe: Recipe::Pack(k) });
    grown.chain(pack).collect()
}

/// The built-in species of preset `p`, at `scale`.
fn grown_preset(p: TreePreset, scale: TreeScale) -> Species {
    Species { id: preset_id(p).to_owned(), name: p.name().to_owned(), recipe: Recipe::Grown(p.params_at(scale)) }
}

/// The species-version of the registry of a new map: its built-in
/// species grow at the game's sizes. Maps of before have 0.
pub const VERSION: u8 = 1;

/// Bring the species of a registry read from disk up to [`VERSION`]: in a
/// map of before 1.5.1, the generator's built-in species it has not edited
/// are kept in it at grand sizes, as they grew then, so that its Forest,
/// Populate and groups grow the trees they did. Gives whether it changed.
pub fn migrate(reg: &mut Registry) -> bool {
    if reg.species_version >= VERSION {
        return false;
    }
    // (The presets of then: the later ones grew at the game's sizes from
    // the start.)
    for p in TreePreset::BEFORE_1_5_2 {
        if !reg.species.iter().any(|s| s.id == preset_id(p)) {
            reg.species.push(grown_preset(p, TreeScale::Grand));
        }
    }
    reg.species_version = VERSION;
    true
}

/// `p` at `scale`: a preset's settings at the other sizes, its wood,
/// leaves, blocks and seed kept; settings of no preset made as much
/// smaller or larger as an oak is.
pub fn rescale(p: &TreeParams, scale: TreeScale) -> TreeParams {
    if p.scale == scale {
        return p.clone();
    }
    if let Some(preset) = TreePreset::of(p) {
        return p.look_on(preset.params_at(scale));
    }
    let (game, grand) = (TreePreset::Oak.params_at(TreeScale::Game), TreePreset::Oak.params_at(TreeScale::Grand));
    let f = if scale == TreeScale::Game { game.height / grand.height } else { grand.height / game.height };
    let mut q = p.clone();
    q.scale = scale;
    q.height = (p.height * f).clamp(5.0, 128.0).round();
    q.trunk = (p.trunk * f).clamp(1.0, 9.0).round();
    q.leaf_size = if scale == TreeScale::Game { p.leaf_size.min(2.2) } else { p.leaf_size.clamp(2.4, 6.0) };
    q
}

/// Whether `id` names a built-in species.
pub fn is_builtin(id: &str) -> bool {
    builtin().iter().any(|s| s.id == id)
}

/// Every species of a map of species `own`: the built-in ones (as `own`
/// edits them), then its own.
pub fn all(own: &[Species]) -> Vec<Species> {
    let mut out: Vec<Species> = builtin().into_iter().map(|b| own.iter().find(|s| s.id == b.id).cloned().unwrap_or(b)).collect();
    let extra: Vec<Species> = own.iter().filter(|s| !out.iter().any(|b| b.id == s.id)).cloned().collect();
    out.extend(extra);
    out
}

/// The species `key` names, among those of a map of species `own`: by its
/// id, else by its name or an older name (`Big oaks`, `Dead tree`), case
/// and spaces aside. A key may make the species' choices after an `@`, as
/// scripts write them: `oak@grand`, `spruce@game+detailed`, `oak@fallen`
/// (`game` or `grand`, `survival` or `detailed`, a form: `alive`, `dead`,
/// `fallen` or `stump`, and an engine: `rules` or `growth`, joined by
/// `+`); the species found is then that one so made, of id the whole key.
pub fn find(own: &[Species], key: &str) -> Option<Species> {
    let key = key.trim();
    if let Some((base, choices)) = key.split_once('@') {
        let mut s = find(own, base)?;
        let Recipe::Grown(p) = &mut s.recipe else { return Some(s) };
        for c in choices.split('+').map(|c| c.trim().to_ascii_lowercase()) {
            match c.as_str() {
                "game" => *p = rescale(p, TreeScale::Game),
                "grand" => *p = rescale(p, TreeScale::Grand),
                "survival" => p.survival = true,
                "detailed" => p.survival = false,
                c => match crate::treegen::Engine::ALL.into_iter().find(|e| e.id() == c) {
                    Some(e) => p.engine = e,
                    None => p.form = crate::treegen::Form::ALL.into_iter().find(|f| f.id() == c)?,
                },
            }
        }
        s.id = format!("{}@{}", s.id, choices.trim().to_ascii_lowercase());
        return Some(s);
    }
    if key.is_empty() || key.eq_ignore_ascii_case("none") {
        return None;
    }
    let every = all(own);
    let id = id_of(key);
    every
        .iter()
        .find(|s| s.id == key)
        .or_else(|| every.iter().find(|s| s.id == id || id_of(&s.name) == id))
        // The generator's Dead tree was written `dead`.
        .or_else(|| (id == "dead_tree").then(|| every.iter().find(|s| s.id == "dead")).flatten())
        .cloned()
}

impl Recipe {
    /// The generator's settings, when it grows them.
    pub fn grown(self) -> Option<TreeParams> {
        match self {
            Recipe::Grown(p) => Some(p),
            Recipe::Pack(_) => None,
        }
    }
}

impl Species {
    /// Its colour in the lists and on the map.
    pub fn color(&self) -> [u8; 3] {
        match &self.recipe {
            Recipe::Grown(p) => crate::objects::guess_color(&if p.leaf_density > 0.0 && p.form.is_alive() { format!("minecraft:{}_leaves", p.leaves) } else { format!("minecraft:{}_log", p.wood) }),
            Recipe::Pack(k) => k.color(),
        }
    }

    /// Whether Grow trees edits its settings (the tree pack's are fixed).
    pub fn is_grown(&self) -> bool {
        matches!(self.recipe, Recipe::Grown(_))
    }

    /// The tree of `origin` (of this species).
    pub fn grow(&self, origin: &Origin) -> ObjectDef {
        let mut def = match &self.recipe {
            Recipe::Grown(p) => {
                let mut q = p.clone();
                q.height = (p.height * origin.scale).max(4.0);
                q.trunk = (p.trunk * origin.scale.sqrt()).max(1.0);
                q.seed = origin.seed;
                if origin.shrink < 1.0 {
                    // Grown small rather than shrunk, as Grow trees makes them.
                    q.height = (q.height * origin.shrink).max(4.0);
                    q.trunk = (q.trunk * origin.shrink.sqrt()).max(1.0);
                    q.leaf_size = p.leaf_size * origin.shrink.sqrt();
                }
                crate::treegen::grow(&q, &self.name)
            }
            Recipe::Pack(k) => {
                let tree = k.trees().swap_remove(origin.variant as usize % VARIANTS);
                if origin.shrink < 1.0 { tree.scaled(origin.shrink, &tree.name) } else { tree }
            }
        };
        def.origin = Some(Box::new(Origin { species: self.id.clone(), ..origin.clone() }));
        def
    }

    /// Its trees as an object layer has them: [`VARIANTS`] full grown,
    /// then as many smaller ones, the first half bushes and the second half
    /// small trees (see [`crate::treepack::sized`]). The tree pack's are
    /// the pack's own, block for block.
    pub fn trees_and_sizes(&self, seed: u64) -> Vec<ObjectDef> {
        let mut defs = match &self.recipe {
            Recipe::Pack(k) => k.trees_and_sizes(),
            Recipe::Grown(_) => {
                let half = VARIANTS / 2;
                (0..2 * VARIANTS)
                    .map(|k| {
                        let shrink = if k < VARIANTS { 1.0 } else if k - VARIANTS < half { 0.4 } else { 0.66 };
                        let o = Origin { species: self.id.clone(), variant: (k % VARIANTS) as u16, scale: 1.0, shrink, seed: seed.wrapping_add((k % VARIANTS) as u64) };
                        let mut d = self.grow(&o);
                        d.name = match k {
                            k if k < VARIANTS => format!("{} {}", self.name, k + 1),
                            k => format!("{} {} ({})", self.name, k % VARIANTS + 1, if shrink < 0.5 { "bush" } else { "small" }),
                        };
                        d
                    })
                    .collect()
            }
        };
        for (k, d) in defs.iter_mut().enumerate() {
            if d.origin.is_none() {
                let shrink = if k < VARIANTS { 1.0 } else if k - VARIANTS < VARIANTS / 2 { 0.4 } else { 0.66 };
                d.origin = Some(Box::new(Origin { species: self.id.clone(), variant: (k % VARIANTS) as u16, scale: 1.0, shrink, seed }));
            }
        }
        defs
    }

    /// The radius of its crown in blocks, about, at a scale of 1.
    pub fn crown(&self) -> f32 {
        match &self.recipe {
            Recipe::Grown(p) => (p.height * p.length * 0.6 * if p.trunk_share >= 1.0 { 0.8 } else { 1.0 }).max(p.leaf_size + 1.5).max(2.0),
            Recipe::Pack(k) => pack_crown(*k),
        }
    }
}

/// The crown of a tree pack kind: half the widest of its trees, measured
/// once.
fn pack_crown(k: TreeKind) -> f32 {
    use std::sync::OnceLock;
    static CROWNS: OnceLock<Vec<f32>> = OnceLock::new();
    let all = CROWNS.get_or_init(|| TreeKind::ALL.iter().map(|k| k.trees().iter().map(|t| t.size[0].max(t.size[2]) as f32 / 2.0).fold(2.0, f32::max)).collect());
    all[TreeKind::ALL.iter().position(|&x| x == k).unwrap_or(0)]
}

/// The objects of `reg` grown from species `key`, by index.
fn grown_from(reg: &Registry, id: &str) -> Vec<usize> {
    // (And those of its choices a script made: `oak@grand`.)
    let made = |o: &str| o == id || o.strip_prefix(id).is_some_and(|rest| rest.starts_with('@'));
    reg.objects.iter().enumerate().filter(|(_, d)| d.origin.as_ref().is_some_and(|o| made(&o.species))).map(|(k, _)| k).collect()
}

/// Keep `species` in the map (in place of the one of its id), then grow
/// every tree the map has of it again, as it now says. Gives how many were
/// grown again.
pub fn save(reg: &mut Registry, species: Species) -> usize {
    let id = species.id.clone();
    match reg.species.iter_mut().find(|s| s.id == id) {
        Some(s) => *s = species,
        None => reg.species.push(species),
    }
    regrow(reg, &id)
}

/// Grow every tree of `reg` made from species `id` again, as the map's
/// species says now; their layers' colours follow. Gives how many.
pub fn regrow(reg: &mut Registry, id: &str) -> usize {
    let Some(s) = find(&reg.species, id) else { return 0 };
    let ks = grown_from(reg, id);
    for &k in &ks {
        let old = &reg.objects[k];
        let origin = old.origin.as_deref().cloned().expect("grown from a species");
        // A tree of the species as a script made it (`oak@grand`) grows of
        // the species saved, so made.
        let made = if origin.species == s.id { None } else { find(&reg.species, &origin.species) };
        let mut def = made.as_ref().unwrap_or(&s).grow(&origin);
        def.name = old.name.clone();
        def.tree_size = old.tree_size;
        def.rules = old.rules.clone();
        reg.objects[k] = def;
    }
    if !ks.is_empty() {
        let color = s.color();
        for l in reg.object_layers.iter_mut().filter(|l| l.name == s.name || l.name == format!("Forest · {}", s.name)) {
            l.color = color;
        }
    }
    ks.len()
}

/// The object layer named after species `s` in `reg`: the one made before
/// (by its name, its trees from that species or the tree pack), or a new
/// one with its trees. Returns its number.
pub fn install(s: &Species, reg: &mut Registry) -> u16 {
    let bushes = matches!(s.recipe, Recipe::Pack(TreeKind::Bush | TreeKind::Azalea));
    let had = reg.object_layers.len();
    let n = install_mix(&s.name, &[(s.clone(), 1)], reg);
    if reg.object_layers.len() > had
        && let Some(l) = n.checked_sub(1).and_then(|k| reg.object_layers.get_mut(k as usize))
    {
        // Bushes grow under the canopy of the trees painted with them.
        l.understory = bushes;
    }
    n
}

/// Whether object `d` is a tree of a species (or of the tree pack or the
/// generator, made before species).
fn is_tree(d: &ObjectDef) -> bool {
    d.origin.is_some() || d.source == crate::treepack::SOURCE || d.source == crate::treegen::SOURCE
}

/// An object layer named `name` of the trees of several species, each
/// with its weight (shared among its variants), the smaller ones only
/// where Tree sizes ask for them. The one made before, by its name and its
/// trees, or a new one. Returns its number.
pub fn install_mix(name: &str, species: &[(Species, u16)], reg: &mut Registry) -> u16 {
    if let Some(k) = reg.object_layers.iter().position(|l| !l.removed && l.name == name && l.objects.iter().all(|o| reg.objects.get(o.0 as usize).is_some_and(is_tree))) {
        return k as u16 + 1;
    }
    let mut objects = Vec::new();
    for (s, weight) in species {
        let first = reg.objects.len() as u32;
        let trees = s.trees_and_sizes(0x5eed);
        let n = trees.len() as u32;
        reg.objects.extend(trees);
        objects.extend((first..first + n).map(|k| (k, if k - first < VARIANTS as u32 { (*weight).max(1) } else { 0 })));
    }
    let indices: Vec<u32> = objects.iter().map(|o| o.0).collect();
    let mut layer = ObjectLayerDef::new(name, &indices, reg);
    layer.objects = objects;
    let reach = indices.iter().map(|&k| reg.objects[k as usize].reach()).max().unwrap_or(2);
    // A forest: crowns may touch, a little.
    layer.spacing = ((reach as f32 * 1.3) as u16 + 2).clamp(3, 64);
    layer.density = 0.75;
    layer.color = species.first().map_or([58, 112, 52], |s| s.0.color());
    reg.add_object_layer(layer)
}

/// A new species of the map, of id free among its species, named `name`.
pub fn new_id(own: &[Species], name: &str) -> String {
    let base = match id_of(name) {
        id if id.is_empty() => "species".to_owned(),
        id => id,
    };
    let every = all(own);
    let mut id = base.clone();
    let mut n = 2;
    while every.iter().any(|s| s.id == id) {
        id = format!("{base}_{n}");
        n += 1;
    }
    id
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn species_are_found_by_id_and_by_older_names() {
        let own: Vec<Species> = Vec::new();
        assert_eq!(builtin().len(), 31);
        for key in ["spruce", "Spruce", "big_oaks", "Big oaks", "Dead tree", "dead", "giant_sequoia", "Giant sequoia", "Tall spruces"] {
            assert!(find(&own, key).is_some(), "{key}");
        }
        assert_eq!(find(&own, "Dead tree").unwrap().id, "dead");
        assert_eq!(find(&own, "Big oaks").unwrap().recipe, Recipe::Pack(TreeKind::BigOak));
        assert!(find(&own, "none").is_none() && find(&own, "").is_none() && find(&own, "baobab").is_none());
        // Every id is unique.
        let ids: std::collections::HashSet<String> = builtin().into_iter().map(|s| s.id).collect();
        assert_eq!(ids.len(), 31);
    }

    #[test]
    fn a_species_edited_in_a_map_grows_its_trees_again_everywhere() {
        let mut reg = Registry::vanilla();
        // A layer of spruces from the species, and a mix with them.
        let spruce = find(&reg.species, "spruce").unwrap();
        let alone = install(&spruce, &mut reg);
        let oak = find(&reg.species, "oak").unwrap();
        let mixed = install_mix("Mixed wood", &[(spruce.clone(), 2), (oak, 1)], &mut reg);
        assert_ne!(alone, mixed);
        let before: Vec<ObjectDef> = reg.objects.clone();
        let made = grown_from(&reg, "spruce").len();
        assert_eq!(made, 4 * VARIANTS, "both layers' spruces, with their smaller ones");
        // Taller drooping spruces: saved in the map, every spruce grows
        // again.
        let Recipe::Grown(mut p) = spruce.recipe.clone() else { panic!() };
        p.gravity = 0.9;
        p.height += 6.0;
        assert_eq!(save(&mut reg, Species { recipe: Recipe::Grown(p.clone()), ..spruce.clone() }), made);
        for (k, (a, b)) in before.iter().zip(&reg.objects).enumerate() {
            let is_spruce = a.origin.as_ref().is_some_and(|o| o.species == "spruce");
            assert_eq!(a.blocks != b.blocks || a.size != b.size, is_spruce, "object {k} {}", a.name);
            assert_eq!(a.name, b.name);
        }
        // The map's spruce is the one every tool finds now, built-in no more.
        assert_eq!(find(&reg.species, "spruce").unwrap().recipe, Recipe::Grown(p));
        assert_eq!(all(&reg.species).len(), 31);
        // Installed again: the same layer.
        assert_eq!(install(&find(&reg.species, "Spruce").unwrap(), &mut reg), alone);
    }

    #[test]
    fn the_tree_pack_species_keep_the_packs_trees() {
        let s = find(&[], "Tall spruces").unwrap();
        let ours: Vec<Vec<u16>> = s.trees_and_sizes(1).into_iter().map(|d| d.blocks).collect();
        let pack: Vec<Vec<u16>> = TreeKind::TallSpruce.trees_and_sizes().into_iter().map(|d| d.blocks).collect();
        assert_eq!(ours, pack);
        // Grown again from their origin, the same trees.
        let again = s.trees_and_sizes(1);
        for d in &again {
            assert_eq!(s.grow(d.origin.as_ref().unwrap()).blocks, d.blocks, "{}", d.name);
        }
        assert_eq!(new_id(&[], "Big oaks"), "big_oaks_2");
        assert_eq!(new_id(&[], "My fir!"), "my_fir");
    }

    #[test]
    fn a_map_of_before_species_keeps_its_trees_and_layers() {
        // A registry saved by 1.5.0: a tree pack layer, a vegetation group
        // naming its tree by the pack's name, no species, no origins.
        let mut reg = Registry::vanilla();
        let layer = install(&find(&[], "big_oaks").unwrap(), &mut reg);
        let mut json = serde_json::to_value(&reg).unwrap();
        for o in json["objects"].as_array_mut().unwrap() {
            o.as_object_mut().unwrap().remove("origin");
        }
        assert!(json.get("species").is_none());
        let mut old: Registry = serde_json::from_value(json).unwrap();
        assert!(old.objects.iter().all(|o| o.origin.is_none()));
        // Found again by every tool rather than added twice.
        let n = (old.object_layers.len(), old.objects.len());
        assert_eq!(TreeKind::BigOak.install(&mut old), layer);
        assert_eq!(crate::treepack::install_mix("Big oaks", &[(TreeKind::BigOak, 1)], &mut old), layer);
        assert_eq!(n, (old.object_layers.len(), old.objects.len()));
        // A group of before, its tree by the pack's name.
        let group = crate::vegetation::find(&old, "Birch copse").unwrap();
        assert!(crate::vegetation::install(&group, &mut old).0.is_some());
        // Saved and read again with species, the same.
        old.species.push(Species { id: "my_fir".into(), name: "My fir".into(), recipe: Recipe::Grown(TreePreset::Spruce.params()) });
        let back: Registry = serde_json::from_str(&serde_json::to_string(&old).unwrap()).unwrap();
        assert_eq!(back, old);
    }

    /// The height of a tree over its foot.
    fn tall(d: &ObjectDef) -> u16 {
        d.size[1] - d.anchor[1]
    }

    #[test]
    fn new_maps_grow_game_trees_of_logs_and_leaves() {
        for p in TreePreset::ALL {
            let s = find(&[], preset_id(p)).unwrap();
            let Recipe::Grown(q) = &s.recipe else { panic!() };
            assert_eq!((q.scale, q.survival), (TreeScale::Game, true), "{}", s.name);
        }
        assert_eq!(Registry::vanilla().species_version, VERSION);
        // A species saved without the choice (of before) is grand.
        let mut json = serde_json::to_value(Species { id: "fir".into(), name: "Fir".into(), recipe: Recipe::Grown(TreePreset::Spruce.params()) }).unwrap();
        json["recipe"]["Grown"].as_object_mut().unwrap().remove("scale");
        let back: Species = serde_json::from_value(json).unwrap();
        assert_eq!(back.recipe.grown().unwrap().scale, TreeScale::Grand);
    }

    #[test]
    fn a_map_of_before_keeps_its_grand_trees() {
        // A registry of 1.5.0: no species version, no species; and one of a
        // build of 1.5.1 with a species of its own, saved before the choice.
        let mut json = serde_json::to_value(Registry::vanilla()).unwrap();
        json.as_object_mut().unwrap().remove("species_version");
        let mut old: Registry = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(old.species_version, 0);
        let origin = |id: &str| Origin { species: id.into(), variant: 0, scale: 1.3, shrink: 1.0, seed: 7 };
        assert!(migrate(&mut old));
        assert!(!migrate(&mut old));
        for p in TreePreset::BEFORE_1_5_2 {
            // As the generator grew them before 1.5.1, block for block.
            let s = find(&old.species, preset_id(p)).unwrap();
            let before = Species { id: preset_id(p).into(), name: p.name().into(), recipe: Recipe::Grown(p.params()) };
            assert_eq!(s, before, "{}", p.name());
            assert_eq!(s.grow(&origin(preset_id(p))), before.grow(&origin(preset_id(p))));
        }
        // Saved and read again: the same, not migrated twice.
        let back: Registry = serde_json::from_str(&serde_json::to_string(&old).unwrap()).unwrap();
        assert_eq!(back, old);
        // One edited of before keeps its own settings.
        let mut edited = TreePreset::Oak.params();
        edited.height = 31.0;
        json["species"] = serde_json::to_value(vec![Species { id: "oak".into(), name: "Oak".into(), recipe: Recipe::Grown(edited.clone()) }]).unwrap();
        json["species"][0]["recipe"]["Grown"].as_object_mut().unwrap().remove("scale");
        let mut old: Registry = serde_json::from_value(json).unwrap();
        migrate(&mut old);
        assert_eq!(find(&old.species, "oak").unwrap().recipe, Recipe::Grown(edited));
        assert_eq!(old.species.len(), TreePreset::BEFORE_1_5_2.len());
    }

    #[test]
    fn a_preset_rescales_both_ways() {
        for p in TreePreset::ALL {
            let mut game = p.params_at(TreeScale::Game);
            game.survival = false;
            game.wood = "cherry".into();
            let grand = rescale(&game, TreeScale::Grand);
            assert_eq!((grand.height, grand.survival, grand.wood.as_str()), (p.params().height, false, "cherry"));
            assert_eq!(rescale(&grand, TreeScale::Game), game);
        }
        // Settings of no preset: as much smaller as an oak.
        let mut own = TreePreset::Oak.params();
        own.height = 40.0;
        let game = rescale(&own, TreeScale::Game);
        assert_eq!(game.scale, TreeScale::Game);
        assert!(game.height < 15.0 && game.trunk == 1.0, "{game:?}");
    }

    #[test]
    fn a_script_makes_the_two_choices() {
        let s = find(&[], "oak@grand+detailed").unwrap();
        let p = s.recipe.clone().grown().unwrap();
        assert_eq!((p.scale, p.survival, s.id.as_str()), (TreeScale::Grand, false, "oak@grand+detailed"));
        assert_eq!(p.height, TreePreset::Oak.params().height);
        assert_eq!(find(&[], "Big oaks@grand").unwrap().recipe, Recipe::Pack(TreeKind::BigOak));
        assert!(find(&[], "oak@huge").is_none());
        let fallen = find(&[], "birch@game+fallen").unwrap().recipe.grown().unwrap();
        assert_eq!((fallen.form, fallen.scale), (crate::treegen::Form::Fallen, TreeScale::Game));
        // Saving the oak grows the script's grand oaks again too, grand.
        let mut reg = Registry::vanilla();
        let layer = install(&s, &mut reg);
        let before: Vec<u16> = reg.object_layer(layer).unwrap().objects.iter().map(|&(o, _)| tall(&reg.objects[o as usize])).collect();
        let mut oak = find(&[], "oak").unwrap();
        if let Recipe::Grown(p) = &mut oak.recipe {
            p.wood = "birch".into();
        }
        assert!(save(&mut reg, oak) > 0);
        let after: Vec<u16> = reg.object_layer(layer).unwrap().objects.iter().map(|&(o, _)| tall(&reg.objects[o as usize])).collect();
        assert_eq!(before, after);
        assert!(reg.objects.iter().any(|o| o.palette.iter().any(|b| b.contains("birch_log"))));
    }

    #[test]
    fn a_species_saved_grand_grows_grand_wherever_it_grows() {
        // Edited once in Grow trees: Populate and groups install it, the
        // Forest grows it, both from the map's species.
        let mut reg = Registry::vanilla();
        let game = tall(&find(&reg.species, "spruce").unwrap().grow(&Origin { species: "spruce".into(), variant: 0, scale: 1.0, shrink: 1.0, seed: 3 }));
        let mut s = find(&reg.species, "spruce").unwrap();
        s.recipe = Recipe::Grown(rescale(&s.recipe.clone().grown().unwrap(), TreeScale::Grand));
        save(&mut reg, s);
        let s = find(&reg.species, "spruce").unwrap();
        let layer = install(&s, &mut reg);
        let populate = reg.object_layer(layer).unwrap().objects.iter().map(|&(o, _)| tall(&reg.objects[o as usize])).max().unwrap();
        let forest = tall(&s.grow(&Origin { species: "spruce".into(), variant: 0, scale: 1.0, shrink: 1.0, seed: 3 }));
        assert!(game <= 12 && populate >= 24 && forest >= 24, "game {game}, populate {populate}, forest {forest}");
    }
}
