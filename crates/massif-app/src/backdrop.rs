//! The background of the home screen, one of four styles:
//! - **Pond**: a pond seen from above in blocks, its own module
//!   ([`crate::pond`]);
//! - **Forest river**: a river through a forest, seen from above in the
//!   same blocks, its water flowing ([`crate::river`]);
//! - **Axolotl**: an axolotl floating on its back in a pond of the same
//!   blocks, among corals ([`crate::axolotl`]);
//! - **Solid colour**: one plain colour, a [`Swatch`] the settings pick.
//!
//! Each follows the theme: light behind the light theme's dark words, dark
//! behind the dark theme's light ones, so that the words read with no
//! surface under them; in high contrast the colours turn to calm greys.

use crate::theme::Palette;
use egui::{Color32, Rect, pos2};
use serde::{Deserialize, Serialize};

/// What the background shows.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
pub enum Style {
    /// A pond seen from above, in blocks: koi, lily pads, willows (see
    /// [`crate::pond`]). The styles of before 1.5.1 come back as the pond.
    #[default]
    #[serde(alias = "Ridges", alias = "Waves", alias = "Pixel", alias = "Prism")]
    Pond,
    /// A river through a forest seen from above, its water flowing (see
    /// [`crate::river`]). The trees of a 1.5.1 beta come back as the river.
    #[serde(alias = "Trees")]
    River,
    /// An axolotl floating on its back in a pond among corals (see
    /// [`crate::axolotl`]).
    Axolotl,
    /// One plain colour.
    Solid,
}

impl Style {
    pub const ALL: [Style; 4] = [Style::Pond, Style::River, Style::Axolotl, Style::Solid];

    pub fn label(self) -> &'static str {
        match self {
            Style::Pond => tn!("Pond"),
            Style::River => tn!("Forest river"),
            Style::Axolotl => tn!("Axolotl"),
            Style::Solid => tn!("Solid colour"),
        }
    }

    /// Frames a second while it moves; none for a plain colour.
    pub fn fps(self) -> f64 {
        match self {
            Style::Pond => crate::pond::FPS,
            Style::River => crate::river::FPS,
            Style::Axolotl => crate::axolotl::FPS,
            Style::Solid => 0.0,
        }
    }
}

/// A plain colour of the background: a pale shade behind the light
/// theme, a deep one of the same hue behind the dark theme, each far enough
/// from the theme's words to read them.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
pub enum Swatch {
    Sand,
    Clay,
    Rose,
    Lilac,
    Periwinkle,
    #[default]
    Sky,
    Lagoon,
    Sage,
    Moss,
    Butter,
    Stone,
    Slate,
}

impl Swatch {
    pub const ALL: [Swatch; 12] = [
        Swatch::Sand,
        Swatch::Clay,
        Swatch::Rose,
        Swatch::Lilac,
        Swatch::Periwinkle,
        Swatch::Sky,
        Swatch::Lagoon,
        Swatch::Sage,
        Swatch::Moss,
        Swatch::Butter,
        Swatch::Stone,
        Swatch::Slate,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Swatch::Sand => tn!("Sand"),
            Swatch::Clay => tn!("Clay"),
            Swatch::Rose => tn!("Rose"),
            Swatch::Lilac => tn!("Lilac"),
            Swatch::Periwinkle => tn!("Periwinkle"),
            Swatch::Sky => tn!("Sky"),
            Swatch::Lagoon => tn!("Lagoon"),
            Swatch::Sage => tn!("Sage"),
            Swatch::Moss => tn!("Moss"),
            Swatch::Butter => tn!("Butter"),
            Swatch::Stone => tn!("Stone"),
            Swatch::Slate => tn!("Slate"),
        }
    }

    /// Its shade behind the light theme and behind the dark one.
    fn shades(self) -> (u32, u32) {
        match self {
            Swatch::Sand => (0xf1e6d2, 0x29231a),
            Swatch::Clay => (0xf2ddd0, 0x2d201b),
            Swatch::Rose => (0xf5dce2, 0x2d1b22),
            Swatch::Lilac => (0xe8e0f4, 0x231d31),
            Swatch::Periwinkle => (0xdde4f7, 0x1b2135),
            Swatch::Sky => (0xd7eaf6, 0x142431),
            Swatch::Lagoon => (0xd4efea, 0x112a28),
            Swatch::Sage => (0xdfeada, 0x1a2619),
            Swatch::Moss => (0xe7e9cf, 0x23251a),
            Swatch::Butter => (0xf6efcb, 0x2a2715),
            Swatch::Stone => (0xe8e7e3, 0x201f1d),
            Swatch::Slate => (0xdfe4ea, 0x1a1e24),
        }
    }

    /// Its colour on the theme of `pal`; a grey of its lightness in high
    /// contrast.
    pub fn colour(self, pal: &Palette) -> Color32 {
        let (light, dark) = self.shades();
        let c = hex(if pal.dark { dark } else { light });
        if pal.high {
            let l = luminance(c).powf(1.0 / 2.2);
            return to_color([l; 3]);
        }
        to_color(c)
    }
}

/// The background as the settings have it: its style, and the colour the
/// plain one takes, kept when another is shown.
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Background {
    pub style: Style,
    pub solid: Swatch,
}

// ------------------------------------------------------------- colours --

/// The relative luminance of `c` (0–1 channels), as contrast ratios take it.
pub fn luminance(c: [f32; 3]) -> f32 {
    let lin = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
}

/// The contrast ratio of two colours, from 1 to 21.
#[cfg(test)]
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let (la, lb) = (luminance(rgb_f(a)), luminance(rgb_f(b)));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// `c` as red, green and blue from 0 to 1.
pub fn rgb_f(c: Color32) -> [f32; 3] {
    [c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0]
}

fn hex(v: u32) -> [f32; 3] {
    [((v >> 16) & 255) as f32 / 255.0, ((v >> 8) & 255) as f32 / 255.0, (v & 255) as f32 / 255.0]
}

fn to_color(c: [f32; 3]) -> Color32 {
    let u = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgb(u(c[0]), u(c[1]), u(c[2]))
}

// ------------------------------------------------------------- preview --

/// The picture of the settings: the pond's, the river's or the axolotl's frames, drawn
/// again only when what they show changes.
#[derive(Default)]
pub struct Preview {
    shown: Option<(PreviewKey, egui::TextureHandle)>,
    pond: crate::pond::Pond,
    river: crate::river::River,
    axolotl: crate::axolotl::Pool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct PreviewKey {
    cols: usize,
    rows: usize,
    dark: bool,
    high: bool,
    style: Style,
    frame: i64,
}

impl Preview {
    /// The texture of `style` (the pond or the river) for a picture of
    /// `size` cells, at frame `frame` (of the style's frames a second), on
    /// the theme of `pal`, and the part of it to show: the lower part of a
    /// home screen of 16 by 10 as wide as the picture.
    pub fn texture(&mut self, ctx: &egui::Context, pal: &Palette, style: Style, size: [usize; 2], frame: i64) -> (egui::TextureId, Rect) {
        let page = crate::home::backdrop_fill(pal);
        let [cols, shown] = size;
        let rows = (cols * 10 / 16).max(shown).max(1);
        let uv = Rect::from_min_max(pos2(0.0, 1.0 - shown as f32 / rows as f32), pos2(1.0, 1.0));
        let key = PreviewKey { cols, rows, dark: pal.dark, high: pal.high, style, frame };
        if let Some((k, texture)) = &self.shown
            && *k == key
        {
            return (texture.id(), uv);
        }
        let t = frame as f64 / style.fps().max(1.0);
        let image = match style {
            Style::River => self.river.frame(pal, page, cols, rows, t),
            Style::Axolotl => self.axolotl.frame(pal, page, cols, rows, t),
            _ => crate::pond::picture(&mut self.pond, pal, page, cols, rows, t),
        };
        match &mut self.shown {
            Some((k, texture)) => {
                texture.set(image, egui::TextureOptions::NEAREST);
                *k = key;
                (texture.id(), uv)
            }
            None => {
                let texture = ctx.load_texture("background preview", image, egui::TextureOptions::NEAREST);
                let id = texture.id();
                self.shown = Some((key, texture));
                (id, uv)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pal(dark: bool, high: bool) -> Palette {
        Palette::themed(dark, high)
    }

    /// Every plain colour reads the theme's words, and its muted ones, in
    /// both themes and in high contrast.
    #[test]
    fn every_swatch_reads_the_words() {
        for dark in [false, true] {
            for high in [false, true] {
                let pal = pal(dark, high);
                for s in Swatch::ALL {
                    let c = s.colour(&pal);
                    let (text, weak) = (contrast(pal.text, c), contrast(crate::home::art_weak(&pal), c));
                    assert!(text >= 7.0, "{s:?} dark {dark} high {high}: words {text:.1}");
                    assert!(weak >= 4.5, "{s:?} dark {dark} high {high}: muted words {weak:.1}");
                }
            }
        }
    }

    /// The styles of before come back as the pond, the plain colour as
    /// saved.
    #[test]
    fn old_styles_read_as_the_pond() {
        for old in ["Ridges", "Waves", "Pixel", "Prism", "Pond"] {
            let b: Background = serde_json::from_str(&format!(r#"{{"style":"{old}","waves":{{"palette":"Lagoon","scale":1.0}},"prism":{{}}}}"#)).unwrap();
            assert_eq!(b, Background::default(), "{old}");
        }
        let b: Background = serde_json::from_str(r#"{"style":"Solid","solid":"Moss"}"#).unwrap();
        assert_eq!((b.style, b.solid), (Style::Solid, Swatch::Moss));
    }
}
