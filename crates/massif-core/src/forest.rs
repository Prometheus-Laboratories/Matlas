//! The trees a terrain graph's Forest node stands on the map: each at its
//! column, one of the map's objects (a variant of a species, grown by the
//! tree generator when the graph was applied), turned and mirrored.
//!
//! Only where they stand is kept, never their blocks: the map, the 3D view
//! and the export ask [`crate::objects::tile_placements`], which stands
//! them on the ground as it is, as it stands the object layers' trees, so
//! a forest of a few hundred thousand trees takes a few megabytes.

use crate::coords::TilePos;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeMap;

/// One tree of a forest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tree {
    /// The column its trunk stands on.
    pub x: i32,
    pub z: i32,
    /// Index into [`crate::registry::Registry::objects`].
    pub object: u32,
    /// The object layer of its species (its map colour, its rules).
    pub layer: u16,
    /// Quarter turns clockwise seen from above, after mirroring.
    pub turn: u8,
    pub mirror: bool,
}

/// The trees of a dimension, by the tile their trunk stands in, each
/// tile's in the order they were given.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Forest {
    tiles: BTreeMap<TilePos, Vec<Tree>>,
}

impl Forest {
    /// The trees given, kept by tile.
    pub fn new(trees: impl IntoIterator<Item = Tree>) -> Self {
        let mut tiles: BTreeMap<TilePos, Vec<Tree>> = BTreeMap::new();
        for t in trees {
            tiles.entry(TilePos::containing(t.x, t.z)).or_default().push(t);
        }
        Self { tiles }
    }

    pub fn is_empty(&self) -> bool {
        self.tiles.is_empty()
    }

    pub fn len(&self) -> usize {
        self.tiles.values().map(Vec::len).sum()
    }

    /// The trees standing in tile `pos`.
    pub fn in_tile(&self, pos: TilePos) -> &[Tree] {
        self.tiles.get(&pos).map_or(&[], Vec::as_slice)
    }

    /// Every tree, tile after tile.
    pub fn trees(&self) -> impl Iterator<Item = &Tree> {
        self.tiles.values().flatten()
    }

    /// The trees outside `keep` go (a graph area applied again replaces
    /// those inside it only).
    pub fn retain(&mut self, mut keep: impl FnMut(&Tree) -> bool) {
        for list in self.tiles.values_mut() {
            list.retain(&mut keep);
        }
        self.tiles.retain(|_, l| !l.is_empty());
    }

    /// The trees of `other` added.
    pub fn extend(&mut self, other: Forest) {
        for (pos, mut list) in other.tiles {
            self.tiles.entry(pos).or_default().append(&mut list);
        }
    }
}

/// In files: zstd-compressed little-endian records of 15 bytes (x, z,
/// object, layer, then the turn with the mirror on its third bit), in base
/// 64.
impl Serialize for Forest {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut bytes = Vec::with_capacity(self.len() * 15);
        for t in self.trees() {
            bytes.extend_from_slice(&t.x.to_le_bytes());
            bytes.extend_from_slice(&t.z.to_le_bytes());
            bytes.extend_from_slice(&t.object.to_le_bytes());
            bytes.extend_from_slice(&t.layer.to_le_bytes());
            bytes.push((t.turn & 3) | if t.mirror { 4 } else { 0 });
        }
        let packed = zstd::bulk::compress(&bytes, 9).map_err(serde::ser::Error::custom)?;
        s.serialize_str(&crate::objects::base64::encode(&packed))
    }
}

impl<'de> Deserialize<'de> for Forest {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = String::deserialize(d)?;
        let packed = crate::objects::base64::decode(&text).ok_or_else(|| serde::de::Error::custom("the trees of a forest are not in base 64"))?;
        let bytes = zstd::stream::decode_all(packed.as_slice()).map_err(serde::de::Error::custom)?;
        let trees = bytes.as_chunks::<15>().0.iter().map(|c| {
            let i32_at = |k: usize| i32::from_le_bytes([c[k], c[k + 1], c[k + 2], c[k + 3]]);
            Tree { x: i32_at(0), z: i32_at(4), object: i32_at(8) as u32, layer: u16::from_le_bytes([c[12], c[13]]), turn: c[14] & 3, mirror: c[14] & 4 != 0 }
        });
        Ok(Forest::new(trees))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_forest_reads_as_it_was_written() {
        let f = Forest::new([
            Tree { x: -3, z: 200, object: 7, layer: 2, turn: 3, mirror: true },
            Tree { x: 5000, z: -129, object: 0, layer: 9, turn: 0, mirror: false },
            Tree { x: 4, z: 4, object: 1, layer: 2, turn: 1, mirror: false },
        ]);
        assert_eq!(f.len(), 3);
        assert_eq!(f.in_tile(TilePos::containing(5000, -129)).len(), 1);
        let text = serde_json::to_string(&f).unwrap();
        assert_eq!(serde_json::from_str::<Forest>(&text).unwrap(), f);
        let mut g = f.clone();
        g.retain(|t| t.layer != 2);
        assert_eq!(g.len(), 1);
    }
}
