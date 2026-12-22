//! The game's block models, for the blocks that are not whole cubes:
//! slabs, stairs, fences, walls, panes, doors, carpets, snow layers,
//! torches, lanterns, the cross of two planes plants are drawn with…
//!
//! A block state picks its models in its `blockstates` file (variants, or
//! the parts of a multipart that apply), each turned by 90° steps; a model
//! takes its elements from the nearest of its parents that has them, and
//! its textures from all of them. Each face of each element becomes a
//! [`Quad`] in the block's space (0 to 1), with its texture, its corner of
//! that texture, and whether the biome tints it.
//!
//! A mod's model may instead be a Wavefront OBJ file (Conquest Reforged's
//! leaves, needles and branches, through `porting_lib:obj` or Forge's
//! loader): its faces, triangles or four-sided, in the block's units, with
//! their texture by the material of its MTL file, a variable of the model.
//! Such a model often reaches past its block.
//!
//! The files are read as the game reads them: from its jar, then the mods'
//! and the resource packs' (a later archive's replace an earlier one's),
//! when a state first needs them (the catalogue keeps only the textures of
//! whole blocks).

use massif_assets::zip::Archive;
use massif_assets::{Catalogue, Texture};
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

/// A face of a model: a parallelogram (or a triangle) from a corner along
/// two edges, in the block's space.
#[derive(Debug, Clone, PartialEq)]
pub struct Quad {
    pub origin: [f32; 3],
    pub u: [f32; 3],
    pub v: [f32; 3],
    /// The texture's key.
    pub texture: Arc<str>,
    /// Where the face is on its texture (0 to 1 across it) at the corner,
    /// at the end of `u` and at the end of `v`.
    pub st: [[f32; 2]; 3],
    /// Only the half of the parallelogram on the corner's side of its
    /// diagonal: a triangle.
    pub triangle: bool,
    pub tinted: bool,
}

impl Quad {
    /// The corners of its face.
    pub fn corners(&self) -> Vec<[f32; 3]> {
        let at = |a: f32, b: f32| [0, 1, 2].map(|k| self.origin[k] + self.u[k] * a + self.v[k] * b);
        if self.triangle { vec![at(0.0, 0.0), at(1.0, 0.0), at(0.0, 1.0)] } else { vec![at(0.0, 0.0), at(1.0, 0.0), at(0.0, 1.0), at(1.0, 1.0)] }
    }
}

/// The models of a game and its mods, read when needed.
pub struct Library {
    archives: Vec<Archive>,
    /// Where each file is: archive and entry, by key.
    states: HashMap<String, (usize, String)>,
    models: HashMap<String, (usize, String)>,
    textures: HashMap<String, (usize, String)>,
    /// The OBJ models and their MTL files, by their whole path
    /// (`conquest:models/block/obj/….obj`).
    meshes: HashMap<String, (usize, String)>,
    parsed: Mutex<HashMap<String, Option<Arc<Value>>>>,
    obj_faces: Mutex<HashMap<String, Option<Arc<Vec<ObjFace>>>>>,
}

impl std::fmt::Debug for Library {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Library({} archives, {} states, {} models)", self.archives.len(), self.states.len(), self.models.len())
    }
}

/// The key of a model or texture reference: the game's without their
/// namespace, a mod's with it (as `massif_assets` keys them).
fn key(path: &str) -> String {
    let path = path.trim();
    path.strip_prefix("minecraft:").or_else(|| path.strip_prefix(':')).unwrap_or(path).to_owned()
}

/// The key of a jar's mesh file, `assets/<namespace>/models/….obj` (or
/// `.mtl`): `<namespace>:models/….obj`, the game's without its namespace.
fn mesh_key(name: &str) -> Option<String> {
    if !(name.ends_with(".obj") || name.ends_with(".mtl")) {
        return None;
    }
    let (ns, path) = name.strip_prefix("assets/")?.split_once('/')?;
    if ns.is_empty() || !path.starts_with("models/") {
        return None;
    }
    Some(if ns == "minecraft" { path.to_owned() } else { format!("{ns}:{path}") })
}

/// The key of a jar's file under `assets/<namespace>/<kind>/`.
fn asset_key(name: &str, kind: &str, ext: &str) -> Option<String> {
    let rest = name.strip_prefix("assets/")?;
    let (ns, rest) = rest.split_once('/')?;
    let path = rest.strip_prefix(kind)?.strip_prefix('/')?.strip_suffix(ext)?;
    if ns.is_empty() || path.is_empty() {
        return None;
    }
    Some(if ns == "minecraft" { path.to_owned() } else { format!("{ns}:{path}") })
}

impl Library {
    /// The archives a catalogue was read from, in its order.
    pub fn of(cat: &Catalogue) -> Self {
        let paths = std::iter::once(cat.source.as_path()).chain(cat.mods.iter().map(|m| m.path.as_path()));
        Self::open(paths)
    }

    pub fn open<'a>(paths: impl Iterator<Item = &'a Path>) -> Self {
        Self::of_archives(paths.filter_map(|p| Archive::open(p).ok()).collect())
    }

    /// Archives already open, a later one's files replacing an earlier's.
    pub fn of_archives(archives: Vec<Archive>) -> Self {
        let mut lib = Library { archives: Vec::new(), states: HashMap::new(), models: HashMap::new(), textures: HashMap::new(), meshes: HashMap::new(), parsed: Mutex::new(HashMap::new()), obj_faces: Mutex::new(HashMap::new()) };
        for archive in archives {
            let k = lib.archives.len();
            for n in archive.names() {
                if let Some(key) = asset_key(n, "models", ".json") {
                    lib.models.insert(key, (k, n.to_owned()));
                } else if let Some(key) = asset_key(n, "blockstates", ".json") {
                    let id = if key.contains(':') { key } else { format!("minecraft:{key}") };
                    lib.states.insert(id, (k, n.to_owned()));
                } else if let Some(key) = asset_key(n, "textures", ".png") {
                    lib.textures.insert(key, (k, n.to_owned()));
                } else if let Some(key) = mesh_key(n) {
                    lib.meshes.insert(key, (k, n.to_owned()));
                }
            }
            lib.archives.push(archive);
        }
        lib
    }

    fn json(&self, cache: &str, file: Option<&(usize, String)>) -> Option<Arc<Value>> {
        if let Some(v) = self.parsed.lock().unwrap().get(cache) {
            return v.clone();
        }
        let v = file.and_then(|(k, n)| self.archives[*k].read(n)?.ok()).and_then(|b| serde_json::from_slice::<Value>(&b).ok()).map(Arc::new);
        self.parsed.lock().unwrap().insert(cache.to_owned(), v.clone());
        v
    }

    /// Whether the archives hold the texture `key`.
    pub fn has_texture(&self, key: &str) -> bool {
        self.textures.contains_key(key)
    }

    /// A texture the catalogue does not hold: its first frame.
    pub fn texture(&self, key: &str) -> Option<Texture> {
        let (k, n) = self.textures.get(key)?;
        let bytes = self.archives[*k].read(n)?.ok()?;
        let img = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png).ok()?.to_rgba8();
        let (w, h) = img.dimensions();
        let side = w.min(h);
        let frame = image::imageops::crop_imm(&img, 0, 0, w, side).to_image();
        Some(Texture { width: w, height: side, rgba: frame.into_raw() })
    }

    /// The faces of the block state `name[properties]`, in the block's
    /// space; empty when it has no model with elements (an entity's block:
    /// a chest, a sign, a bed).
    pub fn quads(&self, name: &str, properties: &[(&str, &str)]) -> Vec<Quad> {
        let Some(state) = self.json(&format!("state {name}"), self.states.get(name)) else { return Vec::new() };
        let mut out = Vec::new();
        for (model, x, y) in models_of(&state, properties) {
            self.model_quads(&model, x, y, &mut out);
        }
        out
    }

    fn model_quads(&self, model: &str, x: i32, y: i32, out: &mut Vec<Quad>) {
        // The model and its parents, the model first.
        let mut chain: Vec<Arc<Value>> = Vec::new();
        let mut current = key(model);
        for _ in 0..16 {
            let Some(m) = self.json(&format!("model {current}"), self.models.get(&current)) else { break };
            let parent = m.get("parent").and_then(Value::as_str).map(key);
            chain.push(m);
            match parent {
                Some(p) => current = p,
                None => break,
            }
        }
        let mut textures: HashMap<String, String> = HashMap::new();
        for m in chain.iter().rev() {
            if let Some(t) = m.get("textures").and_then(Value::as_object) {
                for (k, v) in t {
                    // A name, or since 26.1 `{"sprite": name, …}`.
                    if let Some(v) = v.as_str().or_else(|| v.get("sprite").and_then(Value::as_str)) {
                        textures.insert(k.clone(), v.to_owned());
                    }
                }
            }
        }
        let resolve = |var: &str| -> Option<String> {
            let mut v = var.to_owned();
            for _ in 0..8 {
                match v.strip_prefix('#') {
                    Some(name) => v = textures.get(name)?.clone(),
                    None => return Some(key(&v)),
                }
            }
            None
        };
        // A model from an OBJ file, unless a child gives elements of its own.
        let obj = chain.iter().position(|m| m.get("loader").and_then(Value::as_str).is_some_and(|l| l.ends_with(":obj")));
        let with_elements = chain.iter().position(|m| m.get("elements").is_some());
        if let Some(k) = obj
            && with_elements.is_none_or(|e| e > k)
        {
            let m = &chain[k];
            let flip = ["flip_v", "flip-v"].iter().any(|f| m.get(*f).and_then(Value::as_bool).unwrap_or(false));
            let Some(faces) = m.get("model").and_then(Value::as_str).and_then(|p| self.obj(&key(p))) else { return };
            for f in faces.iter() {
                // Its material's texture: a variable of the model, or a path.
                let texture = match f.texture.strip_prefix('#') {
                    Some(_) => resolve(&f.texture),
                    None => Some(key(f.texture.strip_prefix("textures/").unwrap_or(&f.texture).trim_end_matches(".png"))),
                };
                let Some(texture) = texture.or_else(|| resolve("#particle")) else { continue };
                let st = f.st.map(|[s, t]| [s, if flip { 1.0 - t } else { t }]);
                // The block's units to pixels, as the elements'.
                let px = |p: [f32; 3]| p.map(|c| c * 16.0);
                let mut q = Quad { origin: px(f.p[0]), u: px(sub(f.p[1], f.p[0])), v: px(sub(f.p[2], f.p[0])), texture: Arc::from(texture), st, triangle: f.triangle, tinted: f.tinted };
                turn_state(&mut q, x, y);
                q.origin = q.origin.map(|c| c / 16.0);
                q.u = q.u.map(|c| c / 16.0);
                q.v = q.v.map(|c| c / 16.0);
                out.push(q);
            }
            return;
        }
        let Some(elements) = chain.iter().find_map(|m| m.get("elements").and_then(Value::as_array).cloned()) else { return };
        for el in &elements {
            let corner = |k: &str| -> Option<[f32; 3]> {
                let a = el.get(k)?.as_array()?;
                Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32, a.get(2)?.as_f64()? as f32])
            };
            let (Some(from), Some(to)) = (corner("from"), corner("to")) else { continue };
            let Some(faces) = el.get("faces").and_then(Value::as_object) else { continue };
            let rotation = el.get("rotation").and_then(ElementRotation::of);
            for (dir, face) in faces {
                let Some(texture) = face.get("texture").and_then(Value::as_str).and_then(resolve) else { continue };
                let Some((origin, u, v, default_uv)) = face_frame(dir, from, to) else { continue };
                let uv = face.get("uv").and_then(Value::as_array).and_then(|a| Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32, a.get(2)?.as_f64()? as f32, a.get(3)?.as_f64()? as f32])).unwrap_or(default_uv);
                let turn = (face.get("rotation").and_then(Value::as_i64).unwrap_or(0).rem_euclid(360) / 90) as u8;
                let mut q = Quad { origin, u, v, texture: Arc::from(texture), st: face_st(uv, turn), triangle: false, tinted: face.get("tintindex").is_some() };
                if let Some(r) = &rotation {
                    r.apply(&mut q);
                }
                turn_state(&mut q, x, y);
                // Model space (pixels) to the block's (0 to 1).
                q.origin = q.origin.map(|c| c / 16.0);
                q.u = q.u.map(|c| c / 16.0);
                q.v = q.v.map(|c| c / 16.0);
                out.push(q);
            }
        }
    }
}

impl Library {
    /// The faces of an OBJ model, read once.
    fn obj(&self, path: &str) -> Option<Arc<Vec<ObjFace>>> {
        if let Some(v) = self.obj_faces.lock().unwrap().get(path) {
            return v.clone();
        }
        let read = |key: &str| -> Option<String> {
            let (k, n) = self.meshes.get(key)?;
            String::from_utf8(self.archives[*k].read(n)?.ok()?).ok()
        };
        let faces = read(path).map(|text| {
            // Its MTL files, beside it.
            let dir = path.rsplit_once('/').map_or("", |(d, _)| d);
            let mut textures = HashMap::new();
            for lib in text.lines().filter_map(|l| l.trim().strip_prefix("mtllib ")) {
                if let Some(mtl) = read(&format!("{dir}/{}", lib.trim())) {
                    textures.extend(mtl_textures(&mtl));
                }
            }
            Arc::new(obj_faces(&text, &textures))
        });
        self.obj_faces.lock().unwrap().insert(path.to_owned(), faces.clone());
        faces
    }
}

/// A face of an OBJ model: three corners (the fourth of a parallelogram
/// is p1 + p2 − p0), in the block's units, and the texture's coordinates
/// there (OBJ's, from the bottom up).
#[derive(Debug, Clone, PartialEq)]
struct ObjFace {
    p: [[f32; 3]; 3],
    st: [[f32; 2]; 3],
    triangle: bool,
    texture: String,
    tinted: bool,
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// The texture of each material of an MTL file: `map_Kd`, a model's
/// variable (`#name`) or a texture's path; and whether Forge tints it.
fn mtl_textures(text: &str) -> HashMap<String, (String, bool)> {
    let mut out = HashMap::new();
    let mut current: Option<String> = None;
    for line in text.lines() {
        let mut words = line.split_whitespace();
        match words.next() {
            Some("newmtl") => current = words.next().map(str::to_owned),
            Some("map_Kd") => {
                if let (Some(name), Some(tex)) = (&current, words.next()) {
                    out.entry(name.clone()).or_insert((String::new(), false)).0 = tex.to_owned();
                }
            }
            Some("forge_TintIndex") => {
                if let Some(name) = &current {
                    out.entry(name.clone()).or_insert((String::new(), false)).1 = words.next().and_then(|w| w.parse::<i32>().ok()).is_some_and(|t| t >= 0);
                }
            }
            _ => {}
        }
    }
    out
}

/// The faces of an OBJ file: a four-sided one that is a flat
/// parallelogram, its texture laid evenly, stays whole; any other is cut
/// into triangles from its first corner.
fn obj_faces(text: &str, textures: &HashMap<String, (String, bool)>) -> Vec<ObjFace> {
    let (mut ps, mut ts): (Vec<[f32; 3]>, Vec<[f32; 2]>) = (Vec::new(), Vec::new());
    let mut out = Vec::new();
    let mut material = ("#texture".to_owned(), false);
    let num = |w: Option<&str>| w.and_then(|w| w.parse::<f32>().ok()).unwrap_or(0.0);
    for line in text.lines() {
        let mut words = line.split_whitespace();
        match words.next() {
            Some("v") => ps.push([num(words.next()), num(words.next()), num(words.next())]),
            Some("vt") => ts.push([num(words.next()), num(words.next())]),
            Some("usemtl") => material = words.next().and_then(|m| textures.get(m)).cloned().unwrap_or(("#texture".to_owned(), false)),
            Some("f") => {
                // `v`, `v/vt`, `v//vn` or `v/vt/vn`; negative from the end.
                let at = |i: &str, len: usize| -> Option<usize> {
                    let n: i64 = i.parse().ok()?;
                    let k = if n < 0 { len as i64 + n } else { n - 1 };
                    (0..len as i64).contains(&k).then_some(k as usize)
                };
                let corners: Vec<([f32; 3], [f32; 2])> = words
                    .filter_map(|w| {
                        let mut parts = w.split('/');
                        let p = ps[at(parts.next()?, ps.len())?];
                        let t = parts.next().and_then(|t| at(t, ts.len())).map_or([0.0; 2], |k| ts[k]);
                        Some((p, t))
                    })
                    .collect();
                if corners.len() < 3 {
                    continue;
                }
                let face = |a: usize, b: usize, c: usize, triangle: bool| ObjFace { p: [corners[a].0, corners[b].0, corners[c].0], st: [corners[a].1, corners[b].1, corners[c].1], triangle, texture: material.0.clone(), tinted: material.1 };
                if corners.len() == 4 {
                    // Corners 0, 1, 2, 3 around: from 1 along to 0 and 2.
                    let (p, t) = (|k: usize| corners[k].0, |k: usize| corners[k].1);
                    let far = [0, 1, 2].map(|k| p(0)[k] + p(2)[k] - p(1)[k]);
                    let far_t = [0, 1].map(|k| t(0)[k] + t(2)[k] - t(1)[k]);
                    let flat = (0..3).all(|k| (far[k] - p(3)[k]).abs() < 1e-4) && (0..2).all(|k| (far_t[k] - t(3)[k]).abs() < 1e-5);
                    if flat {
                        out.push(face(1, 0, 2, false));
                        continue;
                    }
                }
                for k in 1..corners.len() - 1 {
                    out.push(face(0, k, k + 1, true));
                }
            }
            _ => {}
        }
    }
    out
}

/// Where a face's corner and the ends of its edges are on its texture (0
/// to 1), from the part `uv` it shows (pixels of 16) turned by `turn` 90°
/// steps.
fn face_st(uv: [f32; 4], turn: u8) -> [[f32; 2]; 3] {
    let at = |a: f32, b: f32| {
        let (s, t) = match turn {
            1 => (b, 1.0 - a),
            2 => (1.0 - a, 1.0 - b),
            3 => (1.0 - b, a),
            _ => (a, b),
        };
        [(uv[0] + (uv[2] - uv[0]) * s) / 16.0, (uv[1] + (uv[3] - uv[1]) * t) / 16.0]
    };
    [at(0.0, 0.0), at(1.0, 0.0), at(0.0, 1.0)]
}

/// The models a state's file picks for `properties`: the first variant
/// that matches, or every part of a multipart that applies, each with its
/// turns around x and y (degrees).
fn models_of(state: &Value, properties: &[(&str, &str)]) -> Vec<(String, i32, i32)> {
    let prop = |k: &str| properties.iter().find(|(p, _)| *p == k).map(|(_, v)| *v);
    let refs = |v: &Value| -> Vec<(String, i32, i32)> {
        let one = |m: &Value| Some((m.get("model")?.as_str()?.to_owned(), m.get("x").and_then(Value::as_i64).unwrap_or(0) as i32, m.get("y").and_then(Value::as_i64).unwrap_or(0) as i32));
        match v {
            // Several weighted models: the first.
            Value::Array(a) => a.first().and_then(one).into_iter().collect(),
            _ => one(v).into_iter().collect(),
        }
    };
    if let Some(variants) = state.get("variants").and_then(Value::as_object) {
        for (k, v) in variants {
            let matches = k.is_empty()
                || k.split(',').all(|pair| match pair.split_once('=') {
                    Some((p, want)) => prop(p).is_none_or(|have| have == want),
                    None => true,
                });
            if matches {
                return refs(v);
            }
        }
        return Vec::new();
    }
    let Some(parts) = state.get("multipart").and_then(Value::as_array) else { return Vec::new() };
    let mut out = Vec::new();
    for part in parts {
        if part.get("when").is_none_or(|w| when(w, &prop)) && let Some(apply) = part.get("apply") {
            out.extend(refs(apply));
        }
    }
    out
}

/// Whether a multipart's condition holds: every property listed takes one
/// of the values (`a|b`), or any of an `OR`, or all of an `AND`.
fn when<'a>(w: &Value, prop: &impl Fn(&str) -> Option<&'a str>) -> bool {
    let Some(map) = w.as_object() else { return false };
    if let Some(any) = map.get("OR").and_then(Value::as_array) {
        return any.iter().any(|c| when(c, prop));
    }
    if let Some(all) = map.get("AND").and_then(Value::as_array) {
        return all.iter().all(|c| when(c, prop));
    }
    map.iter().all(|(k, v)| {
        let want = match v {
            Value::String(s) => s.clone(),
            Value::Bool(b) => b.to_string(),
            Value::Number(n) => n.to_string(),
            _ => return false,
        };
        let have = prop(k).unwrap_or("");
        want.split('|').any(|w| w == have)
    })
}

/// Where a face of an element from `from` to `to` lies (pixels): its
/// corner at the texture's (u0, v0), its edges toward u1 and v1, and the
/// texture's part it shows when the model does not say.
/// A face's corner, its two edges, and the part of its texture.
type Frame = ([f32; 3], [f32; 3], [f32; 3], [f32; 4]);

fn face_frame(dir: &str, f: [f32; 3], t: [f32; 3]) -> Option<Frame> {
    let (dx, dy, dz) = (t[0] - f[0], t[1] - f[1], t[2] - f[2]);
    Some(match dir {
        "up" => ([f[0], t[1], f[2]], [dx, 0.0, 0.0], [0.0, 0.0, dz], [f[0], f[2], t[0], t[2]]),
        "down" => ([f[0], f[1], t[2]], [dx, 0.0, 0.0], [0.0, 0.0, -dz], [f[0], 16.0 - t[2], t[0], 16.0 - f[2]]),
        "north" => ([t[0], t[1], f[2]], [-dx, 0.0, 0.0], [0.0, -dy, 0.0], [16.0 - t[0], 16.0 - t[1], 16.0 - f[0], 16.0 - f[1]]),
        "south" => ([f[0], t[1], t[2]], [dx, 0.0, 0.0], [0.0, -dy, 0.0], [f[0], 16.0 - t[1], t[0], 16.0 - f[1]]),
        "west" => ([f[0], t[1], f[2]], [0.0, 0.0, dz], [0.0, -dy, 0.0], [f[2], 16.0 - t[1], t[2], 16.0 - f[1]]),
        "east" => ([t[0], t[1], t[2]], [0.0, 0.0, -dz], [0.0, -dy, 0.0], [16.0 - t[2], 16.0 - t[1], 16.0 - f[2], 16.0 - f[1]]),
        _ => return None,
    })
}

/// An element's own turn: an angle about an axis through an origin, its
/// faces stretched back across when it says `rescale` (the cross of plants).
struct ElementRotation {
    origin: [f32; 3],
    axis: usize,
    angle: f32,
    rescale: bool,
}

impl ElementRotation {
    fn of(v: &Value) -> Option<Self> {
        let o = v.get("origin")?.as_array()?;
        let origin = [o.first()?.as_f64()? as f32, o.get(1)?.as_f64()? as f32, o.get(2)?.as_f64()? as f32];
        let axis = match v.get("axis")?.as_str()? {
            "x" => 0,
            "y" => 1,
            _ => 2,
        };
        let angle = v.get("angle").and_then(Value::as_f64).unwrap_or(0.0) as f32;
        Some(Self { origin, axis, angle: angle.to_radians(), rescale: v.get("rescale").and_then(Value::as_bool).unwrap_or(false) })
    }

    fn turn(&self, p: [f32; 3]) -> [f32; 3] {
        let (s, c) = self.angle.sin_cos();
        let scale = if self.rescale { 1.0 / c.abs().max(1e-3) } else { 1.0 };
        let (a, b) = match self.axis {
            0 => (1, 2),
            1 => (2, 0),
            _ => (0, 1),
        };
        let mut out = p;
        out[a] = (p[a] * c - p[b] * s) * scale;
        out[b] = (p[a] * s + p[b] * c) * scale;
        out
    }

    fn apply(&self, q: &mut Quad) {
        let rel = [q.origin[0] - self.origin[0], q.origin[1] - self.origin[1], q.origin[2] - self.origin[2]];
        let o = self.turn(rel);
        q.origin = [o[0] + self.origin[0], o[1] + self.origin[1], o[2] + self.origin[2]];
        q.u = self.turn(q.u);
        q.v = self.turn(q.v);
    }
}

/// The state's turns of its model, by 90° steps about the block's middle:
/// first about x, then about y (clockwise seen from above).
fn turn_state(q: &mut Quad, x: i32, y: i32) {
    let about_x = |p: [f32; 3], centre: bool| {
        let c = if centre { 8.0 } else { 0.0 };
        let (py, pz) = (p[1] - c, p[2] - c);
        // 90°: up goes to north.
        [p[0], pz + c, -py + c]
    };
    let about_y = |p: [f32; 3], centre: bool| {
        let c = if centre { 8.0 } else { 0.0 };
        let (px, pz) = (p[0] - c, p[2] - c);
        // 90°: north goes to east.
        [-pz + c, p[1], px + c]
    };
    for _ in 0..(x.rem_euclid(360) / 90) {
        q.origin = about_x(q.origin, true);
        q.u = about_x(q.u, false);
        q.v = about_x(q.v, false);
    }
    for _ in 0..(y.rem_euclid(360) / 90) {
        q.origin = about_y(q.origin, true);
        q.u = about_y(q.u, false);
        q.v = about_y(q.v, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn props<'a>(p: &'a [(&'a str, &'a str)]) -> &'a [(&'a str, &'a str)] {
        p
    }

    #[test]
    fn variants_and_multiparts_pick_their_models() {
        let state: Value = serde_json::from_str(r#"{"variants":{"type=bottom":{"model":"block/oak_slab"},"type=top":{"model":"block/oak_slab_top","x":0}}}"#).unwrap();
        assert_eq!(models_of(&state, props(&[("type", "top"), ("waterlogged", "false")])), vec![("block/oak_slab_top".to_owned(), 0, 0)]);
        let fence: Value = serde_json::from_str(r#"{"multipart":[{"apply":{"model":"block/oak_fence_post"}},{"when":{"north":"true"},"apply":{"model":"block/oak_fence_side","uvlock":true}},{"when":{"east":"true"},"apply":{"model":"block/oak_fence_side","y":90}},{"when":{"OR":[{"north":"false"},{"east":"true|none"}]},"apply":{"model":"x"}}]}"#).unwrap();
        let picked = models_of(&fence, props(&[("north", "true"), ("east", "true"), ("south", "false"), ("west", "false")]));
        assert_eq!(picked, vec![("block/oak_fence_post".to_owned(), 0, 0), ("block/oak_fence_side".to_owned(), 0, 0), ("block/oak_fence_side".to_owned(), 0, 90), ("x".to_owned(), 0, 0)]);
    }

    #[test]
    fn faces_turn_with_the_state() {
        // The north face of a slab, turned 90° about y: the east face.
        let (origin, u, v, _) = face_frame("north", [0.0, 0.0, 0.0], [16.0, 8.0, 16.0]).unwrap();
        let mut q = Quad { origin, u, v, texture: Arc::from("x"), st: [[0.0; 2]; 3], triangle: false, tinted: false };
        turn_state(&mut q, 0, 90);
        let n = [q.u[1] * q.v[2] - q.u[2] * q.v[1], q.u[2] * q.v[0] - q.u[0] * q.v[2], q.u[0] * q.v[1] - q.u[1] * q.v[0]];
        // (Faces are seen from both sides: their normal's sign does not matter.)
        assert!(n[0].abs() > 0.0 && n[1].abs() < 1e-4 && n[2].abs() < 1e-4, "now across x: {n:?}");
        assert!((q.origin[0] - 16.0).abs() < 1e-4, "on the east side: {:?}", q.origin);
        // Upside down (x 180): the top face at the bottom.
        let (origin, u, v, _) = face_frame("up", [0.0, 0.0, 0.0], [16.0, 8.0, 16.0]).unwrap();
        let mut q = Quad { origin, u, v, texture: Arc::from("x"), st: [[0.0; 2]; 3], triangle: false, tinted: false };
        turn_state(&mut q, 180, 0);
        assert!((q.origin[1] - 8.0).abs() < 1e-4, "{:?}", q.origin);
    }

    /// An OBJ model as Conquest Reforged's: its MTL beside it, a material
    /// naming a variable of the model, OBJ's texture flipped; a flat
    /// rectangle stays one face, a bent one becomes two triangles, and the
    /// state turns them.
    #[test]
    fn obj_models_are_read_with_their_materials() {
        let obj = "mtllib plate.mtl\nv 0 0.5 0\nv 1.5 0.5 0\nv 1.5 0.5 1\nv 0 0.5 1\nv 0 0 0\nv 1 0 0\nv 1 1 1\nv 0 0 1\nvt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\nusemtl m\nf 1/1 2/2 3/3 4/4\nf 5/1/1 6/2/1 7/3/1 8/4/1\n";
        let mtl = "newmtl m\nKd 1 1 1\nmap_Kd #needles\n";
        let model = r##"{"loader":"porting_lib:obj","model":"mod:models/block/obj/plate.obj","flip_v":true,"textures":{"needles":"mod:block/needles"}}"##;
        let state = r##"{"variants":{"facing=east":{"model":"mod:block/plate"},"facing=south":{"model":"mod:block/plate","y":90}}}"##;
        let zip = crate::tests::stored_zip(&[
            ("assets/mod/models/block/obj/plate.obj", obj.as_bytes().to_vec()),
            ("assets/mod/models/block/obj/plate.mtl", mtl.as_bytes().to_vec()),
            ("assets/mod/models/block/plate.json", model.as_bytes().to_vec()),
            ("assets/mod/blockstates/plate.json", state.as_bytes().to_vec()),
        ]);
        let lib = Library::of_archives(vec![massif_assets::zip::Archive::from_bytes(zip).unwrap()]);
        let east = lib.quads("mod:plate", &[("facing", "east")]);
        assert_eq!(east.len(), 3, "{east:?}");
        assert!(east.iter().all(|q| &*q.texture == "mod:block/needles"));
        let flat = &east[0];
        assert!(!flat.triangle);
        // Half a block past the east side, at mid height.
        let xs: Vec<f32> = flat.corners().iter().map(|c| c[0]).collect();
        assert!(xs.iter().any(|&x| (x - 1.5).abs() < 1e-5) && flat.corners().iter().all(|c| (c[1] - 0.5).abs() < 1e-5), "{:?}", flat.corners());
        // The corner at OBJ's (1, 0) texture: (1, 1) once flipped.
        let at = |q: &Quad, p: [f32; 3]| -> [f32; 2] {
            let k = q.corners().iter().position(|c| (0..3).all(|i| (c[i] - p[i]).abs() < 1e-5)).unwrap();
            match k {
                0 => q.st[0],
                1 => q.st[1],
                2 => q.st[2],
                _ => [q.st[1][0] + q.st[2][0] - q.st[0][0], q.st[1][1] + q.st[2][1] - q.st[0][1]],
            }
        };
        assert_eq!(at(flat, [1.5, 0.5, 0.0]), [1.0, 1.0]);
        assert_eq!(at(flat, [0.0, 0.5, 1.0]), [0.0, 0.0]);
        assert!(east[1].triangle && east[2].triangle);
        // Turned to the south: past the south side instead.
        let south = lib.quads("mod:plate", &[("facing", "south")]);
        let zs: Vec<f32> = south[0].corners().iter().map(|c| c[2]).collect();
        assert!(zs.iter().any(|&z| (z - 1.5).abs() < 1e-5), "{zs:?}");
    }

    #[test]
    fn a_cross_is_two_planes_across_the_block() {
        let r = ElementRotation { origin: [8.0, 8.0, 8.0], axis: 1, angle: 45f32.to_radians(), rescale: true };
        let (origin, u, v, _) = face_frame("north", [0.8, 0.0, 8.0], [15.2, 16.0, 8.0]).unwrap();
        let mut q = Quad { origin, u, v, texture: Arc::from("x"), st: [[0.0; 2]; 3], triangle: false, tinted: true };
        r.apply(&mut q);
        let end = [q.origin[0] + q.u[0], q.origin[2] + q.u[2]];
        // From corner to corner of the block, diagonally (0.8 to 15.2, as
        // the game's cross).
        assert!(q.origin[0].min(end[0]) < 1.0 && q.origin[0].max(end[0]) > 15.0, "{:?} {:?}", q.origin, end);
        assert!(q.origin[2].min(end[1]) < 1.0 && q.origin[2].max(end[1]) > 15.0, "{:?} {:?}", q.origin, end);
    }
}

#[cfg(test)]
mod game {
    /// The game's own models, read from its jar when it is installed.
    #[test]
    fn the_games_models_have_faces() {
        let Some(Ok(cat)) = massif_assets::load_newest() else { return };
        let lib = super::Library::of(&cat);
        let count = |name: &str, props: &[(&str, &str)]| lib.quads(name, props).len();
        let pane = count("minecraft:glass_pane", &[("east", "true"), ("west", "true"), ("north", "false"), ("south", "false"), ("waterlogged", "false")]);
        let slab = count("minecraft:stone_slab", &[("type", "bottom"), ("waterlogged", "false")]);
        let stairs = count("minecraft:oak_stairs", &[("facing", "north"), ("half", "bottom"), ("shape", "straight"), ("waterlogged", "false")]);
        let poppy = count("minecraft:poppy", &[]);
        eprintln!("faces: pane {pane}, slab {slab}, stairs {stairs}, poppy {poppy}");
        assert_eq!(slab, 6);
        assert!(stairs >= 10 && poppy == 4 && pane > 6, "a cross is two planes, seen from both sides: four faces");
    }
}

