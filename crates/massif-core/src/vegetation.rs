//! Vegetation groups: named sets of what grows together — trees of the
//! tree pack, the map's own object layers (imported palms, cherries) and
//! plants —, each with its share, its sizes and its spacing. A group is
//! reused across biomes: Edit ▸ Populate grows the groups each family of
//! biomes lists (see [`crate::populate::Tuning::groups`]), as an object
//! layer and a ground cover of the group's name.
//!
//! The groups a map uses are kept in its registry
//! ([`crate::registry::Registry::vegetation_groups`]); the user's own are
//! kept by the app as presets. A group is plain data with a name and a
//! category, as the Asset Library will file, sort and rename them.

use crate::objects::ObjectLayerDef;
use crate::registry::{CoverDef, Registry};
use crate::treepack::{TreeKind, VARIANTS};
use serde::{Deserialize, Serialize};

/// A named set of what grows together.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VegetationGroup {
    pub name: String,
    /// Where it is filed ("Desert", "Forest"…).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub category: String,
    pub members: Vec<Member>,
    /// Grows only near water (within 7 blocks), thinning out away from it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub near_water: bool,
}

/// One thing a group grows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Member {
    pub what: Source,
    /// Its share of the group, from 0 to 1 (the shares need not add up
    /// to 1: they are weighed against each other).
    pub weight: f32,
    /// The sizes of a tree pack's trees, from 1 (bushes) to 3 (full
    /// grown), the smallest and the largest.
    #[serde(default = "all_sizes")]
    pub sizes: [u8; 2],
    /// Blocks between two of its objects (0: as its species has it). The
    /// group's layer is spaced by the least of its members'.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub spacing: u16,
}

fn all_sizes() -> [u8; 2] {
    [3, 3]
}

fn is_zero(n: &u16) -> bool {
    *n == 0
}

/// What a member is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Source {
    /// A species of tree, by its id or name (see [`crate::species`]; a
    /// tree pack kind's name, [`TreeKind::name`], before species).
    Tree(String),
    /// An object layer of the map, by its name: its objects, as weighed in
    /// it.
    Layer(String),
    /// A plant, by its block (`minecraft:cactus`).
    Plant(String),
}

impl Member {
    pub fn tree(kind: TreeKind, weight: f32) -> Self {
        Self { what: Source::Tree(kind.name().to_owned()), weight, sizes: all_sizes(), spacing: 0 }
    }

    pub fn plant(block: &str, weight: f32) -> Self {
        Self { what: Source::Plant(block.to_owned()), weight, sizes: all_sizes(), spacing: 0 }
    }

    /// Whether it stands as an object (a tree, a layer's objects) rather
    /// than growing as a plant.
    pub fn is_object(&self) -> bool {
        !matches!(self.what, Source::Plant(_))
    }

    /// What the dialog calls it.
    pub fn label(&self) -> &str {
        match &self.what {
            Source::Tree(s) | Source::Layer(s) => s,
            Source::Plant(s) => s.strip_prefix("minecraft:").unwrap_or(s),
        }
    }
}

impl VegetationGroup {
    /// The share of its members that stand as objects.
    pub fn object_share(&self) -> f32 {
        let total: f32 = self.members.iter().map(|m| m.weight.max(0.0)).sum();
        if total <= 0.0 { 0.0 } else { self.members.iter().filter(|m| m.is_object()).map(|m| m.weight.max(0.0)).sum::<f32>() / total }
    }

    /// The name of the ground cover of its plants.
    pub fn cover_name(&self) -> String {
        format!("{} plants", self.name)
    }
}

/// The groups Massif comes with.
pub fn presets() -> Vec<VegetationGroup> {
    use TreeKind::*;
    let g = |name: &str, category: &str, near_water: bool, members: Vec<Member>| VegetationGroup { name: name.to_owned(), category: category.to_owned(), members, near_water };
    vec![
        g("Desert oasis", "Desert", true, vec![Member::tree(Palm, 0.6), Member::plant("minecraft:dead_bush", 0.3), Member::plant("minecraft:cactus", 0.1)]),
        g("Cherry grove", "Forest", false, vec![Member::tree(Cherry, 0.75), Member::plant("minecraft:pink_petals", 0.25)]),
        g("Birch copse", "Forest", false, vec![Member::tree(Birch, 0.6), Member::tree(BigOak, 0.25), Member::plant("minecraft:poppy", 0.05), Member::plant("minecraft:dandelion", 0.05), Member::plant("minecraft:oxeye_daisy", 0.05)]),
        g("Spruce stand", "Taiga", false, vec![Member::tree(TallSpruce, 0.55), Member::tree(Fir, 0.3), Member::plant("minecraft:fern", 0.15)]),
        g("Acacia scrub", "Savanna", false, vec![Member::tree(Acacia, 0.45), Member { sizes: [1, 2], ..Member::tree(Acacia, 0.2) }, Member::plant("minecraft:tall_dry_grass", 0.35)]),
        g("Swamp willows", "Swamp", true, vec![Member::tree(Willow, 0.7), Member::plant("minecraft:blue_orchid", 0.1), Member::plant("minecraft:short_grass", 0.2)]),
        g("Jungle edge", "Jungle", false, vec![Member::tree(Rainforest, 0.5), Member::tree(Bush, 0.3), Member::plant("minecraft:fern", 0.2)]),
    ]
}

/// The group named `name`: the map's, else Massif's.
pub fn find(reg: &Registry, name: &str) -> Option<VegetationGroup> {
    reg.vegetation_groups.iter().find(|g| g.name == name).cloned().or_else(|| presets().into_iter().find(|g| g.name == name))
}

/// The object layer and the ground cover of `group` in `reg`, added if it
/// has none (and the group kept in the map's groups): `None` for a part
/// it has nothing for.
pub fn install(group: &VegetationGroup, reg: &mut Registry) -> (Option<u16>, Option<u16>) {
    if !reg.vegetation_groups.iter().any(|g| g.name == group.name) {
        reg.vegetation_groups.push(group.clone());
    }
    let layer = install_layer(group, reg);
    let cover = install_cover(group, reg);
    (layer, cover)
}

fn install_layer(group: &VegetationGroup, reg: &mut Registry) -> Option<u16> {
    if let Some(k) = reg.object_layers.iter().position(|l| !l.removed && l.name == group.name) {
        return Some(k as u16 + 1);
    }
    let mut objects: Vec<(u32, u16)> = Vec::new();
    let mut spacing: Option<u16> = None;
    let mut color = None;
    for m in group.members.iter().filter(|m| m.is_object() && m.weight > 0.0) {
        let share = (m.weight * 1000.0).round().max(1.0);
        match &m.what {
            Source::Tree(name) => {
                let Some(species) = crate::species::find(&reg.species, name) else { continue };
                let first = reg.objects.len() as u32;
                let trees = species.trees_and_sizes(0x5eed);
                // The full-grown first, then bushes, then small trees.
                let size_of = |k: usize| if k < VARIANTS { 3 } else if k < VARIANTS + VARIANTS / 2 { 1 } else { 2 };
                let (lo, hi) = (m.sizes[0].clamp(1, 3), m.sizes[1].clamp(1, 3));
                let picked: Vec<usize> = (0..trees.len()).filter(|&k| (lo.min(hi)..=hi.max(lo)).contains(&size_of(k))).collect();
                let reach = trees.iter().map(|t| t.reach()).max().unwrap_or(2);
                reg.objects.extend(trees);
                let each = (share / picked.len().max(1) as f32).round().max(1.0) as u16;
                objects.extend(picked.iter().map(|&k| (first + k as u32, each)));
                spacing = Some(spacing.unwrap_or(u16::MAX).min(if m.spacing > 0 { m.spacing } else { ((reach as f32 * 1.3) as u16 + 2).clamp(3, 64) }));
                color.get_or_insert(species.color());
            }
            Source::Layer(name) => {
                let Some(l) = reg.object_layers.iter().find(|l| !l.removed && &l.name == name) else { continue };
                let total: f32 = l.objects.iter().map(|o| o.1 as f32).sum::<f32>().max(1.0);
                objects.extend(l.objects.iter().map(|&(k, w)| (k, (share * w as f32 / total).round().max(1.0) as u16)));
                spacing = Some(spacing.unwrap_or(u16::MAX).min(if m.spacing > 0 { m.spacing } else { l.spacing }));
                color.get_or_insert(l.color);
            }
            Source::Plant(_) => {}
        }
    }
    if objects.is_empty() {
        return None;
    }
    let indices: Vec<u32> = objects.iter().map(|o| o.0).collect();
    let mut layer = ObjectLayerDef::new(&group.name, &indices, reg);
    layer.objects = objects;
    layer.spacing = spacing.unwrap_or(8).clamp(2, 64);
    layer.density = 0.75;
    layer.soil_only = !group.near_water;
    layer.color = color.unwrap_or([58, 112, 52]);
    Some(reg.add_object_layer(layer))
}

fn install_cover(group: &VegetationGroup, reg: &mut Registry) -> Option<u16> {
    let name = group.cover_name();
    if let Some(n) = reg.cover_by_name(&name) {
        return Some(n);
    }
    let plants: Vec<(&str, u16)> = group
        .members
        .iter()
        .filter(|m| m.weight > 0.0)
        .filter_map(|m| if let Source::Plant(b) = &m.what { Some((b.as_str(), (m.weight * 1000.0).round().max(1.0) as u16)) } else { None })
        .collect();
    if plants.is_empty() {
        return None;
    }
    let share = 1.0 - group.object_share();
    let color = crate::registry::plant_color(plants[0].0).unwrap_or([120, 150, 80]);
    let mut cover = CoverDef::new(&name, color, &plants, (0.15 * share).clamp(0.01, 1.0));
    cover.soil_only = !group.near_water && !plants.iter().any(|p| p.0.contains("cactus") || p.0.contains("dead_bush"));
    Some(reg.add_cover(cover))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_group_installs_its_layer_and_cover_once() {
        let mut reg = Registry::vanilla();
        let oasis = find(&reg, "Desert oasis").unwrap();
        assert!((oasis.object_share() - 0.6).abs() < 1e-6);
        let (layer, cover) = install(&oasis, &mut reg);
        let (layer, cover) = (layer.unwrap(), cover.unwrap());
        let l = reg.object_layer(layer).unwrap();
        assert_eq!((l.name.as_str(), l.soil_only), ("Desert oasis", false));
        let c = reg.cover(cover).unwrap();
        assert_eq!(c.name, "Desert oasis plants");
        let blocks: Vec<&str> = c.plants.iter().map(|p| p.0.as_str()).collect();
        assert_eq!(blocks, ["minecraft:dead_bush", "minecraft:cactus"]);
        assert_eq!(c.plants[0].1, 3 * c.plants[1].1, "dead bushes 30 %, cacti 10 %");
        // Kept in the map, and found there again.
        assert_eq!(reg.vegetation_groups, vec![oasis.clone()]);
        let n = (reg.object_layers.len(), reg.covers.len());
        assert_eq!(install(&oasis, &mut reg), (Some(layer), Some(cover)));
        assert_eq!(n, (reg.object_layers.len(), reg.covers.len()));
        // Sizes: the scrub's small acacias come from the smaller variants.
        let scrub = find(&reg, "Acacia scrub").unwrap();
        let l = install(&scrub, &mut reg).0.unwrap();
        assert!(reg.object_layer(l).unwrap().objects.len() > VARIANTS);
        // Serialised as plain data.
        let json = serde_json::to_string(&oasis).unwrap();
        assert_eq!(serde_json::from_str::<VegetationGroup>(&json).unwrap(), oasis);
    }
}
