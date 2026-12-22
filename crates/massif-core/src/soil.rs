//! The ground a tree grows on: a Forest's rule (any ground, or only some
//! blocks, never some others), read against the block at the top of the
//! ground where its trunk stands and around it.
//!
//! The blocks are listed by their ids (`minecraft:podzol`, or `podzol` for
//! the game's), `#soil` standing for every soil the game and the mods'
//! blocks have (see [`crate::registry::is_soil`]: grass blocks, dirts,
//! podzol, mycelium, moss, mud, and the mods' grounds by their names).

use crate::compose::{Materializer, TileStack};
use crate::coords::{TilePos, local_index};
use crate::world::Dimension;
use crate::registry::Registry;
use std::collections::HashMap;

/// What every soil is called in a list of blocks.
pub const SOIL: &str = "#soil";

/// Where trees may grow.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GrowsOn {
    /// Only on the blocks of `only` (else on any ground).
    pub limited: bool,
    /// The blocks they grow on, by their ids or [`SOIL`].
    pub only: Vec<String>,
    /// The blocks they never grow on, whatever `only` says.
    pub exclude: Vec<String>,
    /// How much of the ground around a trunk must be of those blocks, from
    /// 0 (the trunk's block alone) to 1 (all of it).
    pub around: f32,
    /// How far around, in blocks; 0: the reach of the tree's crown.
    pub radius: f32,
}

/// The block ids of a list written by hand: split at commas, spaces and
/// semicolons, the game's namespace given to those without one.
pub fn parse_list(text: &str) -> Vec<String> {
    text.split([',', ' ', ';', '\n'])
        .map(str::trim)
        .filter(|w| !w.is_empty())
        .map(|w| {
            let w = w.to_ascii_lowercase();
            if w.starts_with('#') || w.contains(':') { w } else { format!("minecraft:{w}") }
        })
        .collect()
}

fn matches(list: &[String], name: &str) -> bool {
    list.iter().any(|b| if b == SOIL { crate::registry::is_soil(name) } else { b == name })
}

impl GrowsOn {
    /// Any ground: what Forests did before they had a rule.
    pub fn any() -> Self {
        Self::default()
    }

    /// Whether it lets trees grow anywhere.
    pub fn is_any(&self) -> bool {
        !self.limited && self.exclude.is_empty()
    }

    /// Whether a tree may stand on block `state` (with or without its
    /// properties).
    pub fn allows(&self, state: &str) -> bool {
        let name = state.split('[').next().unwrap_or(state);
        !matches(&self.exclude, name) && (!self.limited || matches(&self.only, name))
    }

    /// Whether a tree whose crown reaches `crown` blocks may stand at
    /// `(x, z)`, the block at the top of the ground of each column given by
    /// `top` (None off the map): its trunk's block allowed and, with
    /// [`GrowsOn::around`], that share of the columns within the radius.
    pub fn keeps(&self, x: i32, z: i32, crown: f32, mut top: impl FnMut(i32, i32) -> Option<String>) -> bool {
        if self.is_any() {
            return true;
        }
        match top(x, z) {
            Some(b) if self.allows(&b) => {}
            _ => return false,
        }
        if self.around <= 0.0 {
            return true;
        }
        let r = if self.radius > 0.0 { self.radius } else { crown }.clamp(1.0, 32.0);
        // At most nine columns across: a step of a few blocks on a wide
        // crown.
        let step = (r / 4.0).ceil().max(1.0) as i32;
        let ri = r.floor() as i32;
        let (mut seen, mut good) = (0u32, 0u32);
        let mut dz = -ri / step * step;
        while dz <= ri {
            let mut dx = -ri / step * step;
            while dx <= ri {
                if (dx * dx + dz * dz) as f32 <= r * r
                    && let Some(b) = top(x + dx, z + dz)
                {
                    seen += 1;
                    good += u32::from(self.allows(&b));
                }
                dx += step;
            }
            dz += step;
        }
        seen == 0 || good as f32 >= self.around * seen as f32 - 1e-4
    }
}

/// The blocks at the top of the ground of a dimension, column by column,
/// as the export lays them (the terrain's top block of the column, or the
/// one under the water); each tile gathered once.
pub struct Tops<'a> {
    dim: &'a Dimension,
    mat: Materializer<'a>,
    reg: &'a Registry,
    stacks: HashMap<TilePos, Option<TileStack<'a>>>,
    spans: Vec<crate::compose::Span>,
    fluids: Vec<(i32, i32)>,
}

impl<'a> Tops<'a> {
    pub fn new(dim: &'a Dimension, reg: &'a Registry, seed: i64) -> Self {
        Self { dim, mat: Materializer::new(reg, seed, dim.min_y), reg, stacks: HashMap::new(), spans: Vec::new(), fluids: Vec::new() }
    }

    /// The block at the top of column `(x, z)`, None off the map.
    pub fn at(&mut self, x: i32, z: i32) -> Option<String> {
        let pos = TilePos::containing(x, z);
        let dim = self.dim;
        let stack = self.stacks.entry(pos).or_insert_with(|| TileStack::new(dim, pos, false)).as_ref()?;
        let cell = local_index(x, z);
        stack.spans(cell, &mut self.spans);
        let top = *self.spans.last()?;
        stack.fluids(cell, &self.spans, &mut self.fluids);
        let wet = self.fluids.iter().any(|f| f.0 == top.y1);
        Some(self.reg.block(self.mat.block(&top, x, top.y1 - 1, z, wet)).state.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn soil() -> GrowsOn {
        GrowsOn { limited: true, only: parse_list(SOIL), ..GrowsOn::default() }
    }

    #[test]
    fn soil_lets_trees_grow_on_dirt_not_rock() {
        let g = soil();
        for b in ["minecraft:grass_block[snowy=true]", "minecraft:dirt", "minecraft:podzol", "minecraft:mud", "minecraft:moss_block", "conquest:forest_floor"] {
            assert!(g.allows(b), "{b}");
        }
        for b in ["minecraft:stone", "minecraft:basalt", "minecraft:smooth_basalt", "minecraft:sand", "minecraft:blackstone"] {
            assert!(!g.allows(b), "{b}");
        }
        let mut g = g;
        g.only.extend(parse_list("sand"));
        g.exclude = parse_list("coarse_dirt");
        assert!(g.allows("minecraft:sand") && !g.allows("minecraft:coarse_dirt") && g.allows("minecraft:dirt"));
        assert!(GrowsOn::any().allows("minecraft:basalt") && GrowsOn::any().is_any());
    }

    #[test]
    fn a_lone_soil_block_in_rock_grows_no_tree_when_soil_is_needed_around() {
        // A single dirt block in basalt.
        let top = |x: i32, z: i32| Some(if x == 0 && z == 0 { "minecraft:dirt" } else { "minecraft:basalt" }.to_owned());
        let mut g = soil();
        assert!(g.keeps(0, 0, 4.0, top));
        assert!(!g.keeps(1, 0, 4.0, top));
        g.around = 0.5;
        assert!(!g.keeps(0, 0, 4.0, top));
        // A soil island of radius 6 keeps its middle, not its edge.
        let island = |x: i32, z: i32| Some(if x * x + z * z <= 36 { "minecraft:grass_block" } else { "minecraft:stone" }.to_owned());
        assert!(g.keeps(0, 0, 4.0, island));
        assert!(!g.keeps(6, 0, 4.0, island));
    }
}
