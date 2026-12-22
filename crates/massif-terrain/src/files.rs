//! Files on disk for graphs that read them: images decoded once and kept
//! while they do not change, paths relative to a folder (the world's).

use crate::kernel::{Env, Image};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// An environment with files and no map: what tests and the command line
/// use, and what the app wraps with its map.
#[derive(Debug, Default)]
pub struct DiskEnv {
    root: PathBuf,
    images: Mutex<HashMap<PathBuf, (u64, Arc<Image>)>>,
}

impl DiskEnv {
    /// Relative paths are read from `root`.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into(), images: Mutex::default() }
    }

    pub fn resolve(&self, path: &str) -> PathBuf {
        let p = Path::new(path);
        if p.is_absolute() { p.to_path_buf() } else { self.root.join(p) }
    }
}

/// A file's stamp: its modification time and length, mixed; 0 when it
/// cannot be read.
pub fn stamp(path: &Path) -> u64 {
    match std::fs::metadata(path) {
        Ok(m) => {
            let t = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos() as u64);
            crate::util::hash_str(&format!("{t}:{}", m.len())) | 1
        }
        Err(_) => 0,
    }
}

/// An image file decoded: grey images as one channel, others as four
/// (RGBA); integers from 0 to 1, floating-point values as stored. A
/// `.raw` or `.r16` file is a square of little-endian 16-bit samples. An
/// OpenEXR file is read as one grey channel (its `Y`, or its colours'
/// luminance) fitted from its lowest to its highest value to 0–1, as
/// [`massif_core::heightmap::read`] does.
pub fn decode(path: &Path) -> Option<Image> {
    let ext = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).unwrap_or_default();
    if ext == BAKE_EXT {
        return read_bake(path).ok();
    }
    if ext == "exr" {
        let map = massif_core::heightmap::read(path).ok()?;
        return Some(Image { width: map.width as u32, height: map.height as u32, channels: 1, data: map.data });
    }
    if ext == "raw" || ext == "r16" {
        let bytes = std::fs::read(path).ok()?;
        let n = ((bytes.len() / 2) as f64).sqrt() as usize;
        if n == 0 || n * n * 2 != bytes.len() {
            return None;
        }
        let data = bytes.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b) as f32 / 65535.0).collect();
        return Some(Image { width: n as u32, height: n as u32, channels: 1, data });
    }
    let img = image::open(path).ok()?;
    let (width, height) = (img.width(), img.height());
    use image::DynamicImage::*;
    match img {
        ImageLuma8(_) | ImageLumaA8(_) | ImageLuma16(_) | ImageLumaA16(_) => Some(Image { width, height, channels: 1, data: img.to_luma32f().into_raw() }),
        other => Some(Image { width, height, channels: 4, data: other.to_rgba32f().into_raw() }),
    }
}

/// The extension of a baked result.
pub const BAKE_EXT: &str = "mbake";
const BAKE_MAGIC: &[u8; 8] = b"MBAKE\0\0\x01";

/// Writes `grid` (one plane, the whole terrain at its level) as a baked
/// result: a header (magic, samples a side, level), then its samples as
/// little-endian floats, compressed. The heights are stored as they are,
/// so that reading them back gives the very same numbers on any machine.
pub fn write_bake(path: &Path, grid: &crate::kernel::Grid) -> std::io::Result<()> {
    use std::io::Write;
    if grid.rect.w != grid.rect.h || grid.rect.x != 0 || grid.rect.z != 0 {
        return Err(std::io::Error::other("a baked result covers the whole terrain"));
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut raw = Vec::with_capacity(grid.rect.area() * 4);
    for v in grid.plane(0) {
        raw.extend_from_slice(&v.to_le_bytes());
    }
    let packed = zstd::encode_all(&raw[..], 3)?;
    let tmp = path.with_extension("mbake.part");
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(BAKE_MAGIC)?;
    f.write_all(&grid.rect.w.to_le_bytes())?;
    f.write_all(&(grid.lod as u32).to_le_bytes())?;
    f.write_all(&packed)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, path)
}

/// A baked result as an image of one channel: its samples as stored (in
/// blocks, not from 0 to 1), its level in `channels`' place being read
/// by [`baked_level`].
fn read_bake(path: &Path) -> std::io::Result<Image> {
    let bytes = std::fs::read(path)?;
    let bad = || std::io::Error::other("not a baked result");
    if bytes.len() < 16 || &bytes[..8] != BAKE_MAGIC {
        return Err(bad());
    }
    let n = u32::from_le_bytes(bytes[8..12].try_into().map_err(|_| bad())?);
    let lod = u32::from_le_bytes(bytes[12..16].try_into().map_err(|_| bad())?);
    let raw = zstd::decode_all(&bytes[16..])?;
    if raw.len() != n as usize * n as usize * 4 || lod > 16 {
        return Err(bad());
    }
    let data = raw.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
    // A baked image's height says its level: n rows, plus the level.
    Ok(Image { width: n, height: n + lod, channels: 1, data })
}

/// The level a baked image was made at (see [`read_bake`]), and its
/// samples a side.
pub fn baked_level(img: &Image) -> (i8, u32) {
    ((img.height - img.width) as i8, img.width)
}

impl Env for DiskEnv {
    fn file_stamp(&self, path: &str) -> u64 {
        stamp(&self.resolve(path))
    }

    fn image(&self, path: &str) -> Option<Arc<Image>> {
        let full = self.resolve(path);
        let s = stamp(&full);
        if s == 0 {
            return None;
        }
        if let Some((kept, img)) = self.images.lock().expect("lock").get(&full)
            && *kept == s
        {
            return Some(img.clone());
        }
        let img = Arc::new(decode(&full)?);
        self.images.lock().expect("lock").insert(full, (s, img.clone()));
        Some(img)
    }
}
