//! The Generator Viewer's choices of how to look, kept in the app's
//! settings rather than in the map: 2D or 3D, Clay, Sides, the backdrop,
//! contours, Relief, Mask, the preview's resolution, the sun, the render
//! settings (clouds, the sea…) and Live. Changed in a viewer, they are the
//! app's; a viewer opened, a map opened or Massif started again shows them.
//! The camera, the node pinned and the link between viewers stay the map's.

use super::panel::TerrainPanel;
use super::shade::Surface;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ViewerPrefs {
    pub three_d: bool,
    pub clay: bool,
    pub sides: bool,
    pub sky: bool,
    pub contours: bool,
    /// Arrows over a wind in 2D.
    pub wind: bool,
    pub relief: f32,
    pub mask: f32,
    pub resolution: u32,
    /// The sun's azimuth and elevation, in degrees.
    pub sun: [f32; 2],
    /// Clouds, the sea, haze, exposure, the clouds' settings.
    pub render: crate::terrain_view::RenderSettings,
    pub live: bool,
}

impl Default for ViewerPrefs {
    fn default() -> Self {
        let look = super::eval::ViewerLook::default();
        Self { three_d: look.three_d, clay: false, sides: look.sides, sky: look.sky, contours: look.contours, wind: look.wind, relief: look.relief, mask: look.overlay, resolution: look.resolution, sun: look.sun, render: Default::default(), live: false }
    }
}

impl ViewerPrefs {
    /// The choices of the viewer in `p`'s fields.
    pub fn of(p: &TerrainPanel) -> Self {
        let l = &p.look;
        let mut render = p.view3d.render;
        // Worked out each frame from the relief; the sun is `sun`.
        render.exaggeration = 1.0;
        (render.sun_azimuth, render.sun_elevation) = (l.sun[0], l.sun[1]);
        Self { three_d: l.three_d, clay: l.surface == Surface::Clay, sides: l.sides, sky: l.sky, contours: l.contours, wind: l.wind, relief: l.relief, mask: l.overlay, resolution: l.resolution, sun: l.sun, render, live: p.live_on }
    }

    /// Show them in the viewer in `p`'s fields.
    pub fn apply(&self, p: &mut TerrainPanel) {
        let l = &mut p.look;
        l.three_d = self.three_d;
        l.surface = if self.clay { Surface::Clay } else { Surface::Colour };
        l.sides = self.sides;
        l.sky = self.sky;
        l.contours = self.contours;
        l.wind = self.wind;
        l.relief = self.relief.clamp(0.25, 4.0);
        l.overlay = self.mask.clamp(0.0, 1.0);
        l.resolution = if super::viewer::RESOLUTIONS.contains(&self.resolution) { self.resolution } else { 0 };
        if self.sun.iter().all(|v| v.is_finite()) {
            l.sun = [self.sun[0].rem_euclid(360.0), self.sun[1].clamp(4.0, 85.0)];
        }
        let exaggeration = p.view3d.render.exaggeration;
        p.view3d.render = RenderSettings { exaggeration, sun_azimuth: l.sun[0], sun_elevation: l.sun[1], ..self.render };
        if self.live != p.live_on {
            if p.live().is_some() {
                p.set_live(self.live);
            } else {
                p.live_on = self.live;
            }
        }
    }
}

use crate::terrain_view::RenderSettings;

#[cfg(not(test))]
static CURRENT: std::sync::Mutex<Option<ViewerPrefs>> = std::sync::Mutex::new(None);

#[cfg(test)]
thread_local! {
    // Each test its own: tests run side by side.
    static CURRENT: std::cell::Cell<Option<ViewerPrefs>> = const { std::cell::Cell::new(None) };
}

/// The choices kept (none until a viewer's are changed or the settings
/// read).
pub fn current() -> Option<ViewerPrefs> {
    #[cfg(not(test))]
    return *CURRENT.lock().unwrap_or_else(|e| e.into_inner());
    #[cfg(test)]
    return CURRENT.with(|c| c.get());
}

/// Keep `prefs` (`None`: forget them).
pub fn set(prefs: Option<ViewerPrefs>) {
    #[cfg(not(test))]
    {
        *CURRENT.lock().unwrap_or_else(|e| e.into_inner()) = prefs;
    }
    #[cfg(test)]
    CURRENT.with(|c| c.set(prefs));
}
