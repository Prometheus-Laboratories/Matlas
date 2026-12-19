//! The linked game's time of day and weather, which the 3D views follow while
//! the game's **Event sync** is on: the game writes them to `events.json` in
//! the link's folder, every second, with the colours the game draws its sky
//! and clouds in, and its time, which its clouds drift by.

use std::path::Path;
use std::time::{Duration, SystemTime};

use eframe::egui::Color32;
use serde::Deserialize;

use crate::view3d::Sky;

/// Older than this, the file is from a game that is gone, or a switch turned
/// off.
const ALIVE: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Default, Deserialize)]
pub struct Events {
    /// Ticks into the game's day: 0 sunrise, 6000 noon, 18000 midnight.
    time: u32,
    /// How much it rains and thunders, 0 to 1.
    rain: f32,
    thunder: f32,
    /// The colours at the player's eyes, as the game computes them (biome,
    /// hour, weather); a mod from before them says none.
    #[serde(default)]
    sky: Option<[f32; 3]>,
    #[serde(default)]
    fog: Option<[f32; 3]>,
    /// The clouds' colour and how much they hide (0: none).
    #[serde(default)]
    clouds: Option<[f32; 4]>,
    #[serde(default)]
    cloud_height: Option<f32>,
    /// What the sky's light leaves of a surface's colour, the game's
    /// brightness setting counted.
    #[serde(default)]
    light: Option<[f32; 3]>,
    #[serde(default)]
    game_time: Option<u64>,
    /// When the game wrote this.
    #[serde(skip)]
    written: Option<SystemTime>,
}

impl Events {
    pub fn read(dir: &Path) -> Option<Events> {
        let file = dir.join("events.json");
        let written = std::fs::metadata(&file).ok()?.modified().ok()?;
        let age = written.elapsed().unwrap_or_default();
        if age > ALIVE {
            return None;
        }
        let e: Events = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
        // In steps of 5 s of the game's day, so that its shadows are not
        // drawn anew at every tick.
        Some(Events { time: e.time % 24000 / 100 * 100, rain: e.rain.clamp(0.0, 1.0), thunder: e.thunder.clamp(0.0, 1.0), written: Some(written), ..e })
    }

    /// Where the game's clouds have drifted to, in blocks, in steps of a
    /// quarter of one; `moving` carries them on since the game last said.
    pub fn cloud_drift(&self, moving: bool) -> Option<[f32; 2]> {
        let since = if moving { self.written.and_then(|w| w.elapsed().ok()).unwrap_or_default().min(ALIVE) } else { Duration::ZERO };
        let ticks = self.game_time? as f64 + since.as_secs_f64() * 20.0;
        // The game's 0.03 blocks a tick, its texture of 256 cells of 12
        // blocks, and its shift along z.
        let x = (ticks * 0.03).rem_euclid(3072.0);
        Some([((x * 4.0).floor() / 4.0) as f32, 3.96])
    }

    pub fn clouds(&self) -> Option<[f32; 4]> {
        self.clouds
    }

    pub fn cloud_height(&self) -> Option<f32> {
        self.cloud_height
    }

    /// What is left of a surface's colour, linear: 1 when the game does not say.
    pub fn light(&self) -> [f32; 3] {
        self.light.map_or([1.0; 3], |l| l.map(|v| v.clamp(0.0, 1.0).powf(2.2)))
    }

    /// How high the sun is, -1 to 1.
    fn height(&self) -> f32 {
        (self.time as f32 / 24000.0 * std::f32::consts::TAU).sin()
    }

    /// 0 at night, 1 by day, in between around sunrise and sunset.
    pub fn daylight(&self) -> f32 {
        ((self.height() + 0.2) / 0.5).clamp(0.0, 1.0)
    }

    /// Towards the sun, rising in the east (+x); at night towards the moon,
    /// across from it.
    pub fn sun(&self) -> [f32; 3] {
        let a = self.time as f32 / 24000.0 * std::f32::consts::TAU;
        let side = if a.sin() < 0.0 { -1.0 } else { 1.0 };
        let [x, y, z] = [a.cos() * side, (a.sin() * side).max(0.08), -0.3];
        let length = (x * x + y * y + z * z).sqrt();
        [x / length, y / length, z / length]
    }

    /// `sky` at this time and in this weather: orange at the horizon around
    /// sunrise and sunset, dark at night, grey in the rain.
    pub fn sky(&self, sky: Sky) -> Sky {
        if let (Some(zenith), Some(fog)) = (self.sky, self.fog) {
            let rgb = |c: [f32; 3]| c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
            return Sky { zenith: rgb(zenith), horizon: rgb(fog), mist: rgb(fog), ..sky };
        }
        let day = self.daylight();
        let dusk = (1.0 - self.height().abs() / 0.35).clamp(0.0, 1.0);
        let grey = (self.rain * 0.75 + self.thunder * 0.25).clamp(0.0, 1.0);
        let at = |c: [u8; 3], night: [u8; 3], glow: f32| {
            let mut out = mix(night, c, day);
            out = mix(out, [240, 135, 70], dusk * glow);
            let cloudy = [(110.0 * day) as u8 + 8, (116.0 * day) as u8 + 10, (128.0 * day) as u8 + 14];
            mix(out, cloudy, grey)
        };
        Sky { zenith: at(sky.zenith, [6, 9, 22], 0.0), horizon: at(sky.horizon, [20, 27, 52], 0.65), mist: at(sky.mist, [18, 24, 46], 0.4), ..sky }
    }

    /// Laid over the views' image: the night's dark blue, then the rain's
    /// grey.
    pub fn veils(&self) -> [Color32; 2] {
        // The game's own colours and light need none.
        if self.light.is_some() {
            return [Color32::TRANSPARENT; 2];
        }
        let night = ((1.0 - self.daylight()) * 150.0) as u8;
        let rain = (self.rain * 55.0 + self.thunder * 50.0) as u8;
        [Color32::from_rgba_unmultiplied(4, 8, 28, night), Color32::from_rgba_unmultiplied(70, 78, 92, rain)]
    }
}

fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    std::array::from_fn(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noon_is_the_days_sky_and_midnight_dark() {
        let at = |time| Events { time, ..Events::default() };
        assert_eq!(at(6000).sky(Sky::GAME), Sky::GAME);
        assert_eq!(at(6000).veils()[0].a(), 0);
        assert!(at(6000).sun()[1] > 0.9);
        let night = at(18000);
        assert_eq!(night.sky(Sky::GAME).zenith, [6, 9, 22]);
        assert!(night.veils()[0].a() > 100);
        assert!(night.sun()[1] > 0.9, "the moon lights the night from above");
        let dir = std::env::temp_dir().join(format!("massif-events-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("events.json"), r#"{"time": 30042, "rain": 2.0, "thunder": 0.0}"#).unwrap();
        let read = Events::read(&dir).unwrap();
        assert_eq!((read.time, read.rain, read.cloud_drift(false)), (6000, 1.0, None));
        std::fs::write(dir.join("events.json"), r#"{"time": 0, "rain": 0, "thunder": 0, "sky": [0, 0, 0.2], "fog": [0, 0, 0], "clouds": [0.1, 0.1, 0.1, 0.8], "cloud_height": 192.33, "light": [1, 1, 1], "game_time": 102500}"#).unwrap();
        let read = Events::read(&dir).unwrap();
        assert_eq!(read.sky(Sky::GAME).zenith, [0, 0, 51]);
        assert_eq!(read.veils(), [Color32::TRANSPARENT; 2]);
        assert_eq!(read.cloud_drift(false), Some([3.0, 3.96]), "102500 ticks: once round the 3072 blocks, and 3 more");
        let _ = std::fs::remove_dir_all(dir);
    }
}
