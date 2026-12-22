//! What the Minecraft world export remembers and proposes (Settings ▸
//! Export ▸ Minecraft worlds): the folder and the game version of the last
//! export, the version the chosen folder is for (the instance it is in, as
//! its launcher's files say, or the worlds already saved there), and the
//! names of the worlds, from a template of the same tokens as the files'.

use crate::file_names::{Export, Moment, Naming};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The settings of the export of Minecraft worlds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WorldExport {
    /// The folder the last world went to (none: the game's saves).
    pub folder: Option<PathBuf>,
    /// The version the last world was exported for (none: the map's mods'
    /// or the newest game installed).
    pub version: Option<String>,
    /// Propose the version the chosen folder is for.
    pub detect: bool,
    /// The worlds' names, of the tokens of [`crate::file_names::TOKENS`].
    pub template: String,
}

/// The template worlds are named with first: the map's name.
pub const DEFAULT_TEMPLATE: &str = "{name}";

/// Templates offered ready.
pub const PRESETS: [&str; 4] = ["{name}", "{name} {date}", "{name} {counter}", "{name} {date} {time}"];

impl Default for WorldExport {
    fn default() -> Self {
        Self { folder: None, version: None, detect: true, template: DEFAULT_TEMPLATE.to_owned() }
    }
}

impl WorldExport {
    /// The name of a world of the map named `map` exported into `parent`
    /// now: the template's, made a name every system takes, and not that
    /// of a folder already there (`-2`, `-3`… after it otherwise).
    #[cfg(test)]
    pub fn world_name(&self, naming: &Naming, map: &str, size: Option<[u32; 2]>, parent: &Path, when: Moment) -> String {
        free_folder(parent, &self.stem(naming, map, size, when))
    }

    /// The template's name for a world of the map named `map`, before its
    /// folder is made free.
    pub fn stem(&self, naming: &Naming, map: &str, size: Option<[u32; 2]>, when: Moment) -> String {
        let naming = Naming { template: self.template.clone(), ..naming.clone() };
        naming.format(&Export { name: map, kind: tr!("World"), size }, when, naming.counter + 1)
    }
}

/// `stem`, or `stem-2`, `stem-3`… the first that is no folder or file in
/// `parent`.
pub fn free_folder(parent: &Path, stem: &str) -> String {
    let name = |k: u32| if k < 2 { stem.to_owned() } else { format!("{stem}-{k}") };
    (1..10_000).map(name).find(|n| !parent.join(n).exists()).unwrap_or_else(|| name(1))
}

/// Why a version is proposed for a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reason {
    /// The instance the folder is in plays it, as this launcher's files say.
    Instance(&'static str),
    /// The game's own launcher plays it in this folder.
    Launcher,
    /// The world of this name, the last saved in the folder, was saved by it.
    World(String),
}

/// A version proposed for a folder, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detected {
    pub version: String,
    pub reason: Reason,
}

/// The version of the game the worlds of `folder` are for, among
/// `versions` (names and data versions, newest first): that of the
/// instance it is in (a `saves` folder of Prism Launcher, MultiMC,
/// CurseForge, the Modrinth app or the game's launcher), else that of the
/// world last saved there. `None` when nothing says.
pub fn detect(folder: &Path, versions: &[(String, i32)]) -> Option<Detected> {
    // The folder, the instance's game folder over a `saves`, and the
    // instance over its `.minecraft`.
    for dir in folder.ancestors().take(3) {
        if let Some((version, reason)) = instance_version(dir)
            && let Some(name) = closest(&version, versions)
        {
            return Some(Detected { version: name, reason });
        }
    }
    let (world, dv) = last_world(folder)?;
    let name = versions.iter().filter(|(_, v)| *v <= dv).max_by_key(|(_, v)| *v).map(|(n, _)| n.clone())?;
    Some(Detected { version: name, reason: Reason::World(world) })
}

/// The version an instance at `dir` plays, from its launcher's files.
fn instance_version(dir: &Path) -> Option<(String, Reason)> {
    let json = |name: &str| -> Option<serde_json::Value> { serde_json::from_slice(&std::fs::read(dir.join(name)).ok()?).ok() };
    let text = |v: &serde_json::Value, ptr: &str| v.pointer(ptr).and_then(serde_json::Value::as_str).map(str::to_owned);
    if let Some(v) = json("mmc-pack.json")
        && let Some(version) = v.get("components")?.as_array()?.iter().find(|c| c.get("uid").and_then(serde_json::Value::as_str) == Some("net.minecraft")).and_then(|c| text(c, "/version"))
    {
        return Some((version, Reason::Instance("Prism Launcher")));
    }
    if let Ok(cfg) = std::fs::read_to_string(dir.join("instance.cfg"))
        && let Some(version) = cfg.lines().find_map(|l| l.strip_prefix("IntendedVersion="))
    {
        return Some((version.trim().to_owned(), Reason::Instance("MultiMC")));
    }
    if let Some(version) = json("minecraftinstance.json").and_then(|v| text(&v, "/gameVersion")) {
        return Some((version, Reason::Instance("CurseForge")));
    }
    if let Some(version) = json("profile.json").and_then(|v| text(&v, "/game_version")) {
        return Some((version, Reason::Instance("Modrinth")));
    }
    if let Some(version) = json("manifest.json").and_then(|v| text(&v, "/minecraft/version")) {
        return Some((version, Reason::Instance("CurseForge")));
    }
    // The game's launcher: the profile playing in this folder, else the
    // last one played (one with a game folder of its own plays elsewhere).
    let profiles = json("launcher_profiles.json")?;
    let profiles = profiles.get("profiles")?.as_object()?;
    let here = |p: &serde_json::Value| text(p, "/gameDir").is_some_and(|d| Path::new(&d) == dir);
    let own = profiles.values().find(|p| here(p));
    let last = || profiles.values().filter(|p| text(p, "/gameDir").is_none()).max_by_key(|p| text(p, "/lastUsed").unwrap_or_default());
    let id = text(own.or_else(last)?, "/lastVersionId")?;
    // `1.20.1`, `fabric-loader-0.15.11-1.20.1`, `1.20.1-forge-47.2.0`.
    let version = id.split('-').find(|p| p.contains('.') && massif_assets::release_numbers(p).is_some_and(|n| n.first().is_some_and(|&m| m == 1 || m >= 26)))?;
    Some((version.to_owned(), Reason::Launcher))
}

/// The name among `versions` for `version`: itself, else the newest of
/// its line (`1.12` → `1.12.2`), else none.
fn closest(version: &str, versions: &[(String, i32)]) -> Option<String> {
    if let Some((n, _)) = versions.iter().find(|(n, _)| n == version) {
        return Some(n.clone());
    }
    let line = format!("{version}.");
    versions.iter().filter(|(n, _)| n.starts_with(&line)).max_by_key(|(_, v)| *v).map(|(n, _)| n.clone())
}

/// The world last saved in `folder` (a folder of worlds, or a world), by
/// its `level.dat`: its folder's name and the data version it was saved by.
fn last_world(folder: &Path) -> Option<(String, i32)> {
    let mut worlds: Vec<PathBuf> = vec![folder.to_path_buf()];
    if let Ok(read) = std::fs::read_dir(folder) {
        worlds.extend(read.flatten().map(|e| e.path()).filter(|p| p.is_dir()));
    }
    worlds
        .into_iter()
        .filter_map(|w| {
            let file = w.join("level.dat");
            let when = std::fs::metadata(&file).and_then(|m| m.modified()).ok()?;
            let dv = data_version(&std::fs::read(&file).ok()?)?;
            Some((when, w.file_name()?.to_string_lossy().into_owned(), dv))
        })
        .max_by_key(|(when, _, _)| *when)
        .map(|(_, name, dv)| (name, dv))
}

/// The `DataVersion` of a `level.dat` (gzipped NBT): the int of that name,
/// found in its bytes. `None` before 1.9, which wrote none.
pub fn data_version(level_dat: &[u8]) -> Option<i32> {
    let mut raw = Vec::new();
    std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(level_dat), &mut raw).ok()?;
    // An int tag (3) named DataVersion (11 bytes), then its value.
    let key: &[u8] = b"\x03\x00\x0bDataVersion";
    let at = raw.windows(key.len()).position(|w| w == key)? + key.len();
    raw.get(at..at + 4).map(|b| i32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn versions() -> Vec<(String, i32)> {
        massif_anvil::Target::releases().into_iter().map(|t| (t.name, t.data_version)).collect()
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("massif-world-export-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A level.dat of data version `dv`, as the game writes it.
    fn level_dat(dv: i32) -> Vec<u8> {
        let mut nbt = vec![10, 0, 0, 10, 0, 4];
        nbt.extend_from_slice(b"Data");
        nbt.extend_from_slice(&[8, 0, 9]);
        nbt.extend_from_slice(b"LevelName");
        nbt.extend_from_slice(&[0, 3]);
        nbt.extend_from_slice(b"Old");
        nbt.extend_from_slice(b"\x03\x00\x0bDataVersion");
        nbt.extend_from_slice(&dv.to_be_bytes());
        nbt.extend_from_slice(&[0, 0]);
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        std::io::Write::write_all(&mut gz, &nbt).unwrap();
        gz.finish().unwrap()
    }

    #[test]
    fn the_version_of_each_launchers_instance() {
        let v = versions();
        let saves = |root: &Path, game: &str| {
            let s = root.join(game).join("saves");
            std::fs::create_dir_all(&s).unwrap();
            s
        };
        // Prism Launcher: mmc-pack.json beside the instance's .minecraft.
        let prism = temp("prism");
        std::fs::write(prism.join("mmc-pack.json"), r#"{"components":[{"uid":"net.fabricmc.fabric-loader","version":"0.15.11"},{"uid":"net.minecraft","version":"1.12.2"}]}"#).unwrap();
        std::fs::write(prism.join("instance.cfg"), "name=Old\n").unwrap();
        assert_eq!(detect(&saves(&prism, ".minecraft"), &v), Some(Detected { version: "1.12.2".into(), reason: Reason::Instance("Prism Launcher") }));
        // MultiMC of old: instance.cfg only.
        let multimc = temp("multimc");
        std::fs::write(multimc.join("instance.cfg"), "InstanceType=OneSix\nIntendedVersion=1.16.5\nname=Hills\n").unwrap();
        assert_eq!(detect(&saves(&multimc, "minecraft"), &v), Some(Detected { version: "1.16.5".into(), reason: Reason::Instance("MultiMC") }));
        // CurseForge: minecraftinstance.json at the instance's root, its saves in it.
        let curse = temp("curseforge");
        std::fs::write(curse.join("minecraftinstance.json"), r#"{"name":"Conquest","gameVersion":"1.20.1"}"#).unwrap();
        assert_eq!(detect(&saves(&curse, ""), &v), Some(Detected { version: "1.20.1".into(), reason: Reason::Instance("CurseForge") }));
        // The Modrinth app.
        let modrinth = temp("modrinth");
        std::fs::write(modrinth.join("profile.json"), r#"{"name":"Pack","game_version":"1.21.1","loader":"fabric"}"#).unwrap();
        assert_eq!(detect(&saves(&modrinth, ""), &v), Some(Detected { version: "1.21.1".into(), reason: Reason::Instance("Modrinth") }));
        // The game's launcher: the last profile played, its loader's id cut.
        let vanilla = temp("vanilla");
        std::fs::write(vanilla.join("launcher_profiles.json"), r#"{"profiles":{"a":{"lastVersionId":"1.19.2","lastUsed":"2024-01-01T00:00:00Z"},"b":{"lastVersionId":"fabric-loader-0.15.11-1.21.11","lastUsed":"2026-12-01T00:00:00Z"},"c":{"lastVersionId":"1.8.9","gameDir":"/elsewhere","lastUsed":"2027-01-01T00:00:00Z"}}}"#).unwrap();
        assert_eq!(detect(&saves(&vanilla, ""), &v), Some(Detected { version: "1.21.11".into(), reason: Reason::Launcher }));
        // A version of a line the list names only by its last release.
        assert_eq!(closest("1.12", &[("1.12.2".into(), 1343), ("1.13".into(), 1519)]), Some("1.12.2".into()));
        for d in [prism, multimc, curse, modrinth, vanilla] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    #[test]
    fn the_version_of_the_worlds_saved_there() {
        let v = versions();
        let dir = temp("worlds");
        assert_eq!(detect(&dir, &v), None, "an empty folder says nothing");
        let old = dir.join("Old");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("level.dat"), level_dat(2586)).unwrap();
        assert_eq!(data_version(&level_dat(2586)), Some(2586));
        // 2586 is 1.16.5's.
        assert_eq!(detect(&dir, &v), Some(Detected { version: "1.16.5".into(), reason: Reason::World("Old".into()) }));
        // A newer world saved since wins; a data version between two
        // releases is the older's (a snapshot of the next).
        std::thread::sleep(std::time::Duration::from_millis(20));
        let new = dir.join("New");
        std::fs::create_dir_all(&new).unwrap();
        std::fs::write(new.join("level.dat"), level_dat(3466)).unwrap();
        assert_eq!(detect(&dir, &v).map(|d| d.version), Some("1.20.1".into()));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn world_names_follow_the_template_and_take_a_free_folder() {
        let dir = temp("names");
        let when = Moment { year: 2026, month: 12, day: 9, hour: 14, minute: 5, second: 9 };
        let naming = Naming { counter: 6, ..Naming::default() };
        let w = WorldExport::default();
        assert_eq!(w.world_name(&naming, "Middle-earth", None, &dir, when), "Middle-earth");
        std::fs::create_dir_all(dir.join("Middle-earth")).unwrap();
        assert_eq!(w.world_name(&naming, "Middle-earth", None, &dir, when), "Middle-earth-2");
        let w = WorldExport { template: "{name}: {date} #{counter}".into(), ..WorldExport::default() };
        assert_eq!(w.world_name(&naming, "A/B", None, &dir, when), "A-B- 2026-12-09 #007");
        let _ = std::fs::remove_dir_all(dir);
    }
}
