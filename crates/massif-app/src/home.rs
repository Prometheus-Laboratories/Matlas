//! The home screen: where Massif opens, and where a new map is made.
//!
//! No map is shown before there is one. On the left, the ways in — a new
//! map, a map from a height map, a map of one's own to open, a WorldPainter
//! world to import — and the maps opened lately; in the middle, the
//! settings of a new map with its preview. Behind them, ridges drawn in
//! dots, lit by the accent colour.

use crate::backdrop;
use crate::theme::{self, Icon, Palette, RichTextExt};
use crate::widgets::{Field, Part, button_group, input_group};
use egui::{Align, Align2, Color32, CursorIcon, FontId, Rect, Response, RichText, Sense, Stroke, StrokeKind, TextureHandle, Ui, UiBuilder, pos2, vec2};
use massif_core::generate::{FromHeightmap, GenParams, Landform};
use massif_core::graph::Template;
use massif_core::materials::Palette as BlockPalette;
use massif_core::heightmap::Heightmap;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::SystemTime;

/// Width of the sidebar.
const SIDEBAR: f32 = 268.0;
/// Between the settings of a new map and its preview.
const GUTTER: f32 = 20.0;
/// The least room the settings take beside the preview.
const MIN_SETTINGS: f32 = 430.0;
/// The height of a row of settings: their controls (input and button groups).
const ROW_H: f32 = 30.0;

/// What the middle of the home screen shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    NewMap,
    FromHeightmap,
}

/// The settings of a new map, and its preview.
pub struct NewMap {
    pub params: GenParams,
    pub seed: String,
    pub width: i32,
    pub depth: i32,
    /// The terrains a new map starts with (for the surface and the preview).
    pub registry: massif_core::Registry,
    /// A template of the terrain generator to make the relief with, rather
    /// than the landform.
    pub template: Option<Template>,
    /// The block palettes to make it of (those of Massif, the player's).
    pub palettes: Vec<BlockPalette>,
    /// It may be wider than 65,536 blocks (Settings ▸ Experimental).
    pub large_maps: bool,
    /// Its land picked when it is made, by its seed, among the landforms
    /// and the templates ([`surprise_pool`]).
    pub surprise: bool,
    /// The sentence names the sea level: without it, the land's own (63).
    pub sea: bool,
}

impl NewMap {
    pub fn new(registry: massif_core::Registry) -> Self {
        let params = GenParams {
            name: String::new(),
            seed: random_seed(),
            ..GenParams::default()
        };
        Self {
            seed: params.seed.to_string(),
            width: params.tiles_x * 128,
            depth: params.tiles_z * 128,
            params,
            registry,
            template: None,
            palettes: vec![BlockPalette::vanilla()],
            large_maps: false,
            surprise: false,
            sea: false,
        }
    }

    /// The settings as the generator takes them.
    #[cfg(test)]
    pub fn params(&self) -> GenParams {
        self.made().0
    }

    /// The land as the sentence names it.
    fn land_label(&self) -> String {
        if self.surprise {
            return tr!("a surprise").to_owned();
        }
        crate::i18n::tr_name(self.template.map_or(self.params.landform.label(), |t| t.label())).to_owned()
    }

    /// What the map is made with: the settings as the generator takes them,
    /// and the template its relief is made from, if any; a surprise picked
    /// by the seed.
    pub fn made(&self) -> (GenParams, Option<Template>) {
        let mut p = self.params.clone();
        let mut template = self.template;
        if self.surprise {
            let pool = surprise_pool();
            let k = ((parse_seed(&self.seed) as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 32) as usize % pool.len();
            match pool[k] {
                Land::Form(l) => (p.landform, template) = (l, None),
                Land::Template(t) => template = Some(t),
                Land::Surprise => {}
            }
        }
        p.seed = parse_seed(&self.seed);
        p.tiles_x = (self.width + 127) / 128;
        p.tiles_z = (self.depth + 127) / 128;
        if p.name.trim().is_empty() {
            p.name = tr!("New World").into();
        }
        // A template makes the relief on the Terrain side: the map starts
        // flat.
        if template.is_some() {
            p.landform = Landform::Flat;
            p.level = None;
            p.flat_height = p.sea_level as f32 + 1.0;
        }
        (p, template)
    }
}

/// A land the sentence offers.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Land {
    Form(Landform),
    Template(Template),
    Surprise,
}

/// The lands Surprise me picks among: every landform but the flat one,
/// and the templates that make a relief of their own.
fn surprise_pool() -> Vec<Land> {
    let forms = Landform::ALL.into_iter().filter(|l| *l != Landform::Flat).map(Land::Form);
    forms.chain(Template::ALL.into_iter().filter(|t| !t.reads_the_map()).map(Land::Template)).collect()
}

/// A height map picked to make a map of, and how.
pub struct HeightmapPick {
    pub path: PathBuf,
    pub map: Arc<Heightmap>,
    pub how: FromHeightmap,
    pub picture: Option<TextureHandle>,
    /// How tall its settings were last laid out (see [`NewMap`]).
    rows: f32,
}

impl HeightmapPick {
    /// Read the height map at `path`.
    pub fn read(ctx: &egui::Context, path: PathBuf) -> Result<Self, String> {
        let map = massif_core::heightmap::read(&path).map_err(|e| e.to_string())?;
        let side = 256usize;
        let (w, h) = (side, (side * map.height / map.width.max(1)).clamp(16, 512));
        let pixels: Vec<u8> = (0..w * h)
            .map(|k| (map.sample((k % w) as f32 * map.width as f32 / w as f32, (k / w) as f32 * map.height as f32 / h as f32) * 255.0) as u8)
            .collect();
        let picture = ctx.load_texture("height map", egui::ColorImage::from_gray([w, h], &pixels), egui::TextureOptions::LINEAR);
        let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or(tr!("Height map")).to_owned();
        let (min_y, max_y) = massif_core::generate::VANILLA_LIMITS;
        // An EXR of heights (blocks or metres): its lowest and highest at
        // their own heights, fitted into the world's.
        let (low, high) = match map.range {
            Some([lo, hi]) if hi - lo > 1.5 => (lo.clamp(min_y as f32 + 1.0, max_y as f32 - 2.0), hi.clamp(min_y as f32 + 2.0, max_y as f32 - 1.0)),
            _ => (20.0, 230.0),
        };
        Ok(Self {
            path,
            map: Arc::new(map),
            how: FromHeightmap {
                name,
                scale: 1.0,
                low,
                high,
                sea_level: 63,
                min_y,
                max_y,
            },
            picture: Some(picture),
            rows: 5.0 * (ROW_H + 14.0) - 14.0,
        })
    }
}

/// What the home screen asks the application to do.
#[derive(Debug, Clone)]
pub enum HomeAction {
    /// Make a new map; with a template, its relief made from it.
    Create(GenParams, Option<Template>),
    FromHeightmap(Arc<Heightmap>, FromHeightmap),
    PickHeightmap,
    /// A new world from the relief of a real place.
    RealPlace,
    /// Open a map of one's own (`.massif`).
    Open,
    /// Import a WorldPainter world.
    Import,
    /// Import a Minecraft world.
    ImportMinecraft,
    OpenRecent(PathBuf),
    /// Take a map off the list of recent ones.
    Forget(PathBuf),
    Reveal(PathBuf),
    /// Open a sample map: made from this template, its relief built.
    Sample(Template),
    /// Back to the map that was open.
    Back,
    Settings,
    /// A file let go over the window.
    Dropped(PathBuf),
    /// What is new in the newer version out.
    Update,
    /// The block palettes window.
    EditPalettes,
    /// Host a map or join someone's.
    Team,
}

/// When maps were last changed, `None` for those that are not there.
type Ages = Vec<(PathBuf, Option<SystemTime>)>;

pub struct Home {
    pub page: Page,
    pub new_map: NewMap,
    pub heightmap: Option<HeightmapPick>,
    /// The name of the map open before, to go back to.
    pub back_to: Option<String>,
    /// The pond's frames, while it is the background.
    pond: Option<crate::pond::View>,
    axolotl: Option<crate::axolotl::View>,
    /// The river's frames, while it is the background.
    river: Option<crate::river::View>,
    /// The frame the background stands at while it does not move.
    still_frame: i64,
    /// What is behind it (the settings).
    pub background: backdrop::Background,
    /// The waves shown still at this time, in seconds (the tests' renders).
    pub wave_time: Option<f64>,
    /// When each recent map was last changed (`None`: it is not there),
    /// read on a thread of its own: a map on a drive that is gone, or on a
    /// network share that does not answer, would hold up the window.
    ages: HashMap<PathBuf, Option<SystemTime>>,
    ages_asked: Option<Receiver<Ages>>,
    ages_at: f64,
    /// Make the pictures (the preview, the samples') and read the recent
    /// maps in the frame itself, as tests want; the app makes them on other
    /// threads, so that its first frame waits on none of it.
    pub in_frame: bool,
    /// Whether the ridges or the picture behind move (the settings).
    pub animate: bool,
    /// It goes on moving while another window is in front (the settings).
    pub animate_unfocused: bool,
    /// A newer version out, by its number: a line above Settings says so.
    pub update: Option<String>,
    logo: Option<TextureHandle>,
    /// How tall what is written in the middle was last laid out: lifted
    /// when it would not fit under the top margin.
    content_height: f32,
    /// The picture's rect, as last laid out (the veil follows it).
    art: Rect,
    /// The samples' pictures, and those being drawn.
    sample_pictures: HashMap<Template, TextureHandle>,
    sample_drawing: Option<Receiver<(Template, egui::ColorImage)>>,
}

/// The sample maps the home screen offers: made from templates of the
/// terrain generator when one is opened, so that none is shipped.
pub const SAMPLES: [Template; 3] = [Template::Alpine, Template::Archipelago, Template::FloatingMountains];

/// The side of a sample map, in blocks.
const SAMPLE_SIDE: i32 = 768;

/// The settings a sample map is made with: always the same, a flat map
/// whose relief the template builds.
pub fn sample_params(t: Template) -> GenParams {
    let mut p = GenParams {
        name: crate::i18n::tr_name(t.label()).to_owned(),
        seed: 20_240_611 + t as i64,
        tiles_x: SAMPLE_SIDE / 128,
        tiles_z: SAMPLE_SIDE / 128,
        ..GenParams::default()
    };
    p.landform = Landform::Flat;
    p.level = None;
    p.flat_height = p.sea_level as f32 + 1.0;
    p
}

impl Home {
    pub fn new(registry: massif_core::Registry) -> Self {
        Self {
            page: Page::NewMap,
            new_map: NewMap::new(registry),
            heightmap: None,
            back_to: None,
            pond: None,
            axolotl: None,
            river: None,
            still_frame: 0,
            background: backdrop::Background::default(),
            wave_time: None,
            ages: HashMap::new(),
            ages_asked: None,
            ages_at: f64::NEG_INFINITY,
            in_frame: cfg!(test),
            animate: true,
            animate_unfocused: true,
            update: None,
            logo: None,
            content_height: 0.0,
            art: Rect::NOTHING,
            sample_pictures: HashMap::new(),
            sample_drawing: None,
        }
    }

    /// Show the home screen over the whole of `ui`. `recent`: the maps
    /// opened lately; `note`: a message to show, and whether it is an error.
    pub fn ui(&mut self, ui: &mut Ui, recent: &[PathBuf], note: Option<(&str, bool)>) -> Option<HomeAction> {
        let pal = Palette::of(ui);
        let full = ui.max_rect();
        let side_w = SIDEBAR.min(full.width() * 0.4);
        let sidebar = Rect::from_min_size(full.min, vec2(side_w, full.height()));
        let main = Rect::from_min_max(pos2(sidebar.max.x, full.min.y), full.max);
        let mut action = None;
        if self.logo.is_none() {
            self.logo = image::load_from_memory(include_bytes!("../assets/icon.png")).ok().map(|img| {
                let img = img.to_rgba8();
                let size = [img.width() as usize, img.height() as usize];
                ui.ctx()
                    .load_texture("massif logo", egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()), egui::TextureOptions::LINEAR)
            });
        }

        crate::startup::frame_step(ui.ctx(), "the home screen: the waves behind it");
        self.paint_backdrop(ui, main);
        ui.painter().rect_filled(sidebar, 0, sidebar_fill(&pal));
        ui.painter().vline(sidebar.max.x - 0.5, sidebar.y_range(), Stroke::new(1.0, pal.border));

        let mut side = ui.new_child(
            UiBuilder::new()
                .id_salt("home sidebar")
                .max_rect(sidebar.shrink2(vec2(12.0, 0.0)))
                .layout(egui::Layout::top_down(Align::Min)),
        );
        crate::startup::frame_step(ui.ctx(), "the home screen: the side bar and the recent maps");
        self.sidebar(&mut side, recent, &mut action);
        crate::startup::frame_step(ui.ctx(), "the home screen: the new map's settings and preview");
        let mut centre = ui.new_child(UiBuilder::new().id_salt("home main").max_rect(main));
        self.main(&mut centre, main, &mut action);

        // What happened, at the bottom.
        if let Some((text, error)) = note {
            let painter = ui.painter_at(main);
            let galley = painter.layout_no_wrap(text.to_owned(), FontId::proportional(12.5), pal.text);
            let back = Rect::from_center_size(pos2(main.center().x, main.bottom() - 34.0), galley.size() + vec2(28.0, 14.0));
            painter.rect(back, 10, theme::mix(sidebar_fill(&pal), pal.text, 0.04), Stroke::new(1.0, if error { pal.danger } else { pal.border }), StrokeKind::Inside);
            painter.galley(back.min + vec2(14.0, 7.0), galley, pal.text);
        }

        // Files let go over the window open, or make a map.
        let (hovering, dropped) = ui.ctx().input(|i| (!i.raw.hovered_files.is_empty(), i.raw.dropped_files.first().map(|f| f.path().to_path_buf())));
        if hovering {
            let painter = ui.painter_at(full);
            let zone = main.shrink(18.0);
            painter.rect(zone, 16, pal.accent.gamma_multiply(0.10), Stroke::new(1.5, pal.accent), StrokeKind::Inside);
            painter.text(zone.center(), Align2::CENTER_CENTER, tr!("Drop it to open it"), FontId::proportional(18.0), pal.text);
        }
        if let Some(path) = dropped {
            action = Some(HomeAction::Dropped(path));
        }
        if action.is_none()
            && self.back_to.is_some()
            && !ui.ctx().egui_wants_keyboard_input()
            && ui.input(|i| i.key_pressed(egui::Key::Escape))
        {
            action = Some(HomeAction::Back);
        }
        action
    }

    // ------------------------------------------------------------ sidebar --

    fn sidebar(&mut self, ui: &mut Ui, recent: &[PathBuf], action: &mut Option<HomeAction>) {
        let pal = Palette::of(ui);
        self.read_ages(ui.ctx(), recent);
        // Room for the window's buttons, on macOS.
        ui.add_space(if cfg!(target_os = "macos") { 44.0 } else { 16.0 });
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            if let Some(logo) = &self.logo {
                ui.image((logo.id(), vec2(22.0, 22.0)));
            }
            ui.label(RichText::new(tr!("Massif")).bold().size(15.0));
        });
        ui.add_space(16.0);
        if nav(ui, Icon::Plus, tr!("New map"), self.page == Page::NewMap).clicked() {
            self.page = Page::NewMap;
        }
        if nav(ui, Icon::ImageUp, tr!("From a height map"), self.page == Page::FromHeightmap).clicked() {
            self.page = Page::FromHeightmap;
        }
        if nav(ui, Icon::FolderOpen, tr!("Open a map…"), false).on_hover_text(tr!("A Massif map (.massif)")).clicked() {
            *action = Some(HomeAction::Open);
        }
        if nav(ui, Icon::Import, tr!("Import from WorldPainter…"), false).on_hover_text(tr!("A WorldPainter world (.world)")).clicked() {
            *action = Some(HomeAction::Import);
        }
        if nav(ui, Icon::Import, tr!("Import a Minecraft world…"), false).on_hover_text(tr!("A Minecraft Java world: its folder, or its region files (.mca)")).clicked() {
            *action = Some(HomeAction::ImportMinecraft);
        }
        if nav(ui, Icon::Users, tr!("Work Together…"), false).on_hover_text(tr!("Join someone's map, with their invite link or their computer's address, or host yours")).clicked() {
            *action = Some(HomeAction::Team);
        }
        ui.add_space(20.0);
        ui.horizontal(|ui| {
            ui.add_space(10.0);
            ui.label(RichText::new(tr!("Samples")).size(11.5).color(pal.weak));
        });
        ui.add_space(4.0);
        self.sample_rows(ui, action);
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            ui.add_space(10.0);
            ui.label(RichText::new(tr!("Recent maps")).size(11.5).color(pal.weak));
        });
        ui.add_space(4.0);
        let bottom = if self.back_to.is_some() { 84.0 } else { 52.0 };
        let list = ui.available_height() - bottom;
        egui::ScrollArea::vertical()
            .id_salt("recent maps")
            .max_height(list.max(40.0))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                if recent.is_empty() {
                    empty_state(ui);
                }
                for path in recent {
                    let row = recent_row(ui, path, self.ages.get(path).copied());
                    if row.clicked() {
                        *action = Some(HomeAction::OpenRecent(path.clone()));
                    }
                    row.context_menu(|ui| {
                        if ui.button(theme::with_icon(Icon::FolderSearch, crate::jobs::reveal_label())).clicked() {
                            *action = Some(HomeAction::Reveal(path.clone()));
                        }
                        if ui.button(theme::with_icon(Icon::X, tr!("Remove from the list"))).clicked() {
                            *action = Some(HomeAction::Forget(path.clone()));
                        }
                    });
                }
            });
        ui.with_layout(egui::Layout::bottom_up(Align::Min), |ui| {
            ui.add_space(12.0);
            if nav(ui, Icon::Settings, tr!("Settings"), false).on_hover_text(tr!("Appearance, accessibility, typeface, sounds… (⌘,)")).clicked() {
                *action = Some(HomeAction::Settings);
            }
            if let Some(version) = &self.update
                && update_nav(ui, version).clicked()
            {
                *action = Some(HomeAction::Update);
            }
            if let Some(name) = &self.back_to
                && nav(ui, Icon::ArrowLeft, &tr!("Back to {name}", name), false).on_hover_text(tr!("Esc")).clicked()
            {
                *action = Some(HomeAction::Back);
            }
        });
    }

    // --------------------------------------------------------------- main --

    fn main(&mut self, ui: &mut Ui, area: Rect, action: &mut Option<HomeAction>) {
        let pal = Palette::of(ui);
        let column = column_rect(area, self.content_height, self.page == Page::NewMap);
        let width = column.width();
        let mut ui = ui.new_child(UiBuilder::new().id_salt("home column").max_rect(column).layout(egui::Layout::top_down(Align::Center)));
        let ui = &mut ui;
        // The veil along the foot of the picture, under the words.
        self.art = area;
        ui.painter().add(veil(area, &Ink::of(ui.ctx(), &pal)));
        let (title, subtitle) = match self.page {
            Page::NewMap => (tr!("What will you build?"), None::<&str>),
            Page::FromHeightmap => (tr!("A map from a height map"), Some(tr!("A greyscale picture from Gaea, World Machine or an image editor."))),
        };
        art_label(ui, RichText::new(title).size(TITLE).color(pal.text));
        if let Some(subtitle) = subtitle {
            ui.add_space(2.0);
            art_label(ui, RichText::new(subtitle).size(13.0).color(art_weak(&pal)));
        }
        ui.add_space(if subtitle.is_some() { 22.0 } else { 8.0 });
        // The height map's settings, a picture and fields, on a surface of
        // the card's colour (the new map's sentence has its words haloed).
        let surface = (self.page == Page::FromHeightmap).then(|| ui.painter().add(egui::Shape::Noop));
        let inner = if self.page == Page::NewMap { width } else { width - 34.0 };
        let laid = ui.allocate_ui_with_layout(vec2(inner, 0.0), egui::Layout::top_down(Align::Min), |ui| {
            ui.set_width(inner);
            match self.page {
                Page::NewMap => self.new_map_card(ui, action),
                Page::FromHeightmap => self.heightmap_card(ui, action),
            }
        });
        if let Some(surface) = surface {
            let rect = laid.response.rect.expand2(vec2(17.0, 14.0));
            let edge = if pal.high { pal.control_border() } else { pal.border };
            ui.painter().set(surface, egui::epaint::RectShape::new(rect, theme::CARD_RADIUS, pal.panel, Stroke::new(1.0, edge), StrokeKind::Inside));
        }
        ui.add_space(14.0);
        let links: [(Icon, &str, &str, HomeAction); 4] = [
            (Icon::FolderOpen, tr!("Open a map"), tr!("A Massif map (.massif)"), HomeAction::Open),
            (Icon::Import, tr!("Import from WorldPainter"), tr!("A WorldPainter world (.world)"), HomeAction::Import),
            (Icon::ImageUp, tr!("From a height map"), tr!("A greyscale picture: 16-bit PNG, JPEG, EXR, .r16 or .r32"), HomeAction::PickHeightmap),
            (Icon::Earth, tr!("From a real place"), tr!("The relief of a place on the Earth, at the scale you choose"), HomeAction::RealPlace),
        ];
        if let Some(a) = link_row(ui, &links) {
            if matches!(a, HomeAction::PickHeightmap) {
                self.page = Page::FromHeightmap;
            }
            *action = Some(a);
        }
        ui.add_space(6.0);
        art_label(ui, RichText::new(tr!("or drop a .massif, a .world or a height map on the window")).size(11.5).color(art_weak(&pal)));
        self.content_height = ui.min_rect().height();
    }

    /// The new map, said in a short sentence set large on the picture: "A
    /// [1024 × 1024] map of [Hills ▾] in [Vanilla ▾]", its values in the
    /// accent, typed or picked in place. Under it Create map, then a line
    /// of what it makes whose height, bottom and sea are set in place too.
    fn new_map_card(&mut self, ui: &mut Ui, action: &mut Option<HomeAction>) {
        let pal = Palette::of(ui);
        let nm = &mut self.new_map;
        let sides = if nm.large_maps { LARGE_MAP_SIDES } else { MAP_SIDES };
        // The larger maps turned off again: back within the limit.
        (nm.width, nm.depth) = (nm.width.clamp(*sides.start(), *sides.end()), nm.depth.clamp(*sides.start(), *sides.end()));
        let mut chunks = sentence(tr!("A {size} map of {terrain} in {blocks}"));
        glue_leading_punctuation(&mut chunks);
        let ids = SentenceIds::new();
        let land = nm.land_label();
        let blocks = if nm.params.palette.is_vanilla() { tr!("Vanilla").to_owned() } else { nm.params.palette.name.clone() };
        // Every value as wide as it is (a name cut short past about five
        // ems), its gaps a word's space.
        let (width_text, depth_text) = (nm.width.to_string(), nm.depth.to_string());
        let measure = |ui: &Ui, s: &str, font: &FontId| ui.painter().layout_no_wrap(s.to_owned(), font.clone(), pal.text).size().x;
        let room = ui.available_width();
        // The parts' widths at a scale `k`.
        let layout = |ui: &Ui, k: f32| {
            let font = FontId::proportional(SENTENCE * k);
            let fit = |s: &str| measure(ui, s, &font).min(5.2 * font.size);
            let side = (measure(ui, &width_text, &font) + 2.0, measure(ui, &depth_text, &font) + 2.0);
            let widths: Vec<Vec<f32>> = chunks
                .iter()
                .map(|c| {
                    c.iter()
                        .map(|b| match b {
                            Bit::Word(w) => measure(ui, w, &font),
                            Bit::Slot(Slot::Size) => side.0 + side.1 + LINK_W * k,
                            Bit::Slot(Slot::Terrain) => fit(&land) + CHEVRON_W * k,
                            Bit::Slot(Slot::Blocks) => fit(&blocks) + CHEVRON_W * k,
                            Bit::Slot(_) => 0.0,
                        })
                        .collect()
                })
                .collect();
            let space = measure(ui, "a b", &font) - measure(ui, "ab", &font);
            (font, widths, space, side)
        };
        // On one line if it fits; else cut before the words that lead to
        // the blocks ("in"), and smaller if a line is still too long.
        let line_w = |widths: &[Vec<f32>], space: f32, r: std::ops::Range<usize>| r.clone().map(|c| widths[c].iter().sum::<f32>()).sum::<f32>() + space * r.len().saturating_sub(1) as f32;
        let (_, widths, space, _) = layout(ui, 1.0);
        let n = widths.len();
        let lines: Vec<std::ops::Range<usize>> = if line_w(&widths, space, 0..n) <= room {
            std::iter::once(0..n).collect()
        } else {
            let blocks_at = chunks.iter().position(|c| c.contains(&Bit::Slot(Slot::Blocks))).unwrap_or(n);
            let cut = if blocks_at > 0 && matches!(chunks[blocks_at - 1].as_slice(), [Bit::Word(_)]) { blocks_at - 1 } else { blocks_at };
            if cut == 0 || cut >= n { std::iter::once(0..n).collect() } else { vec![0..cut, cut..n] }
        };
        // Create map at the end of the line where it fits, else under it.
        let button = primary_size(ui, tr!("Create map"), "⏎");
        let gap = 20.0;
        let inline = lines.len() == 1 && line_w(&widths, space, 0..n) + gap + button.x <= room;
        let longest = lines.iter().map(|r| line_w(&widths, space, r.clone())).fold(0.0, f32::max);
        let k = (room / longest).clamp(0.7, 1.0);
        let (font, widths, space, side) = layout(ui, k);
        let line_h = (font.size * 1.5).max(button.y + 4.0);
        let ink = Ink::of(ui.ctx(), &pal);
        let mut button_at = None;
        for line in &lines {
            let (row, _) = ui.allocate_exact_size(vec2(room, line_h), Sense::hover());
            let words = line_w(&widths, space, line.clone());
            let mut x = row.center().x - (if inline { words + gap + button.x } else { words }) / 2.0;
            let mid = row.center().y;
            if inline {
                button_at = Some(Rect::from_min_size(pos2(x + words + gap, mid - button.y / 2.0), button));
            }
            for (c, cw) in chunks[line.clone()].iter().zip(&widths[line.clone()]) {
                for (bit, w) in c.iter().zip(cw) {
                    let field = Rect::from_min_size(pos2(x, mid - line_h / 2.0), vec2(*w, line_h));
                    match bit {
                        Bit::Word(word) => {
                            let g = ui.painter().layout_no_wrap(word.clone(), font.clone(), pal.text);
                            paint_on_art(ui.painter(), pos2(x, mid - g.size().y / 2.0), g, &pal, None);
                        }
                        Bit::Slot(Slot::Size) => {
                            let why = tr!("whole tiles of 128 blocks");
                            let range = *sides.start() as i64..=*sides.end() as i64;
                            // The chain between the sides: linked (as at first,
                            // remembered), typing one sets the other.
                            let key = egui::Id::unique(("home size", "linked"));
                            let mut linked = ui.data_mut(|m| *m.get_persisted_mut_or(key, true));
                            let was = (nm.width, nm.depth);
                            let mut v = nm.width as i64;
                            art_number(ui, Rect::from_min_size(field.min, vec2(side.0, line_h)), ids.width, &mut v, range.clone(), 64.0, Some((whole_tiles, why)), &font, pal.accent, &pal, Align2::RIGHT_CENTER);
                            let w = v as i32;
                            let chain = Rect::from_center_size(pos2(field.min.x + side.0 + LINK_W * k / 2.0, mid), vec2(LINK_W * k, line_h * 0.7));
                            let tip = if linked { tr!("Linked: both sides stay equal") } else { tr!("Unlinked: each side set apart") };
                            let r = ui.interact(chain, egui::Id::unique("home size link"), Sense::click()).on_hover_text(tip);
                            r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, linked, tr!("Link the sides")));
                            if r.hovered() {
                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                            }
                            // A quiet chain: the accent while linked, the
                            // words' colour apart.
                            let icon = if linked { Icon::Link } else { Icon::Unlink };
                            let g = ui.painter().layout_no_wrap(theme::glyph(icon).to_string(), FontId::proportional(font.size * 0.72), pal.text);
                            let lit = if linked || r.hovered() || r.has_focus() { Some(pal.accent) } else { None };
                            paint_on_art(ui.painter(), chain.center() - g.size() / 2.0, g, &pal, lit);
                            if r.clicked() {
                                linked = !linked;
                            }
                            let mut v = nm.depth as i64;
                            art_number(ui, Rect::from_min_size(pos2(field.min.x + side.0 + LINK_W * k, field.min.y), vec2(side.1, line_h)), ids.depth, &mut v, range, 64.0, Some((whole_tiles, why)), &font, pal.accent, &pal, Align2::LEFT_CENTER);
                            ui.data_mut(|m| m.insert_persisted(key, linked));
                            (nm.width, nm.depth) = crate::widgets::link_sides(linked, was, (w, v as i32), r.clicked());
                        }
                        Bit::Slot(Slot::Terrain) => {
                            let mut chosen: Option<Land> = None;
                            art_menu(ui, field, "home landform", &land, &font, pal.accent, &pal, |ui| {
                                if ui.selectable_label(nm.surprise, theme::with_icon(Icon::Dices, tr!("Surprise me"))).on_hover_text(tr!("One of the lands below, picked by the map's seed")).clicked() {
                                    chosen = Some(Land::Surprise);
                                }
                                ui.separator();
                                for l in Landform::ALL {
                                    if ui.selectable_label(!nm.surprise && nm.template.is_none() && nm.params.landform == l, crate::i18n::tr_name(l.label())).clicked() {
                                        chosen = Some(Land::Form(l));
                                    }
                                }
                                ui.separator();
                                ui.label(RichText::new(tr!("From the terrain generator")).size(11.0).color(pal.weak));
                                for t in Template::ALL.into_iter().filter(|t| !t.reads_the_map()) {
                                    if ui.selectable_label(!nm.surprise && nm.template == Some(t), crate::i18n::tr_name(t.label())).on_hover_text(crate::i18n::tr_name(t.description())).clicked() {
                                        chosen = Some(Land::Template(t));
                                    }
                                }
                            });
                            match chosen {
                                Some(Land::Form(l)) => (nm.params.landform, nm.template, nm.surprise) = (l, None, false),
                                Some(Land::Template(t)) => (nm.template, nm.surprise) = (Some(t), false),
                                Some(Land::Surprise) => nm.surprise = true,
                                None => {}
                            }
                        }
                        Bit::Slot(Slot::Blocks) => {
                            let mut picked = None;
                            art_menu(ui, field, "home palette", &blocks, &font, pal.accent, &pal, |ui| {
                                for p in &nm.palettes {
                                    let name = if p.is_vanilla() { tr!("Vanilla").to_owned() } else { p.name.clone() };
                                    let on = p.name == nm.params.palette.name || (p.is_vanilla() && nm.params.palette.is_vanilla());
                                    if ui.selectable_label(on, name).clicked() && *p != nm.params.palette {
                                        picked = Some(crate::palettes::Picked::Use(p.clone()));
                                    }
                                }
                                ui.separator();
                                if ui.selectable_label(false, tr!("Edit palettes…")).clicked() {
                                    picked = Some(crate::palettes::Picked::Edit);
                                }
                            });
                            match picked {
                                Some(crate::palettes::Picked::Use(p)) => nm.params.palette = p,
                                Some(crate::palettes::Picked::Edit) => *action = Some(HomeAction::EditPalettes),
                                None => {}
                            }
                        }
                        Bit::Slot(_) => {}
                    }
                    x += w;
                }
                x += space;
            }
        }
        if let Some((warning, too_much)) = size_warning(nm.width, nm.depth, crate::report::ram_bytes()) {
            ui.add_space(4.0);
            let ink = if too_much { pal.danger } else { art_weak(&pal) };
            let room = ui.available_width().min(520.0);
            let mut job = egui::text::LayoutJob::simple(warning.clone(), FontId::proportional(12.0), ink, room);
            job.halign = Align::Center;
            let g = ui.painter().layout_job(job);
            let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), g.size().y), Sense::hover());
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &warning));
            paint_on_art(ui.painter(), pos2(rect.center().x, rect.top()), g, &pal, too_much.then_some(pal.danger));
        }
        // Create map, the app's primary button: at the sentence's end, or
        // under it in a narrow window.
        let (params, template) = nm.made();
        let create = match button_at {
            Some(rect) => primary_in(ui, rect, tr!("Create map"), "⏎"),
            None => {
                ui.add_space(10.0);
                ui.vertical_centered(|ui| primary(ui, tr!("Create map"), "⏎")).inner
            }
        }
        .on_hover_text(tr!("Enter"));
        let enter = !ui.ctx().egui_wants_keyboard_input() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if create.clicked() || enter {
            *action = Some(HomeAction::Create(params.clone(), template));
        }
        // What it makes: "384 high from −64 · sea at 63 · Minecraft Java
        // 1.18+ · about 750 KiB", the first three set in place.
        ui.add_space(4.0);
        let small = FontId::proportional(SUMMARY);
        let height = nm.params.max_y - nm.params.min_y;
        // The small line's values as wide as they are: the line is
        // centred again as they change.
        let height_w = measure(ui, &thousands(height), &small) + CHEVRON_W * 0.6;
        let bottom_w = measure(ui, &nm.params.min_y.to_string(), &small) + 2.0;
        let (sea_on, sea_off) = (tr!("sea at"), tr!("sea off"));
        let sea_number_w = measure(ui, &nm.params.sea_level.to_string(), &small) + 2.0;
        let sea_w = if nm.sea { measure(ui, sea_on, &small) + 4.0 + sea_number_w } else { measure(ui, sea_off, &small) };
        let limits = sentence(tr!("{height} high from {bottom}"));
        let tiles = params.tiles_x as i64 * params.tiles_z as i64;
        let (bottom, top) = massif_core::generate::build_limits(params.min_y, params.max_y);
        let pack = if (bottom, top) != massif_core::generate::VANILLA_LIMITS { tr!(" (with a data pack)") } else { "" };
        let game = crate::palettes::game_of(&params.palette);
        let rest = tr!("{game}{pack}  ·  about {size}", game, pack, size = crate::panels::human((tiles * TILE_BYTES as i64) as u64));
        let dot = "  ·  ";
        let space = measure(ui, "a b", &small) - measure(ui, "ab", &small);
        let limits_w: f32 = limits.iter().flatten().map(|b| match b {
            Bit::Word(w) => measure(ui, w, &small),
            Bit::Slot(Slot::Height) => height_w,
            Bit::Slot(Slot::Bottom) => bottom_w,
            Bit::Slot(_) => 0.0,
        }).sum::<f32>() + space * limits.len().saturating_sub(1) as f32;
        let first_w = limits_w + 2.0 * measure(ui, dot, &small) + sea_w + measure(ui, &rest, &small);
        // In a narrow window, what the game and the size are on a line of
        // their own.
        let one_line = first_w <= room;
        let set_w = limits_w + measure(ui, dot, &small) + sea_w;
        let row_h = SUMMARY * 1.6;
        let (row, _) = ui.allocate_exact_size(vec2(room, row_h), Sense::hover());
        let mid = row.center().y;
        let mut x = row.center().x - (if one_line { first_w } else { set_w }) / 2.0;
        let words = |ui: &Ui, x: &mut f32, text: &str| {
            let g = ui.painter().layout_no_wrap(text.to_owned(), small.clone(), art_weak(&pal));
            let w = g.size().x;
            paint_on_art(ui.painter(), pos2(*x, mid - g.size().y / 2.0), g, &pal, None);
            *x += w;
        };
        for (n, c) in limits.iter().enumerate() {
            if n > 0 {
                x += space;
            }
            for bit in c {
                match bit {
                    Bit::Word(w) => words(ui, &mut x, w),
                    Bit::Slot(Slot::Height) => {
                        let field = Rect::from_min_size(pos2(x, mid - row_h / 2.0), vec2(height_w, row_h));
                        let mut chosen = None;
                        art_menu(ui, field, "home height", &thousands(height), &small, ink.text, &pal, |ui| {
                            for h in height_choices(nm.params.min_y) {
                                let name = if h == 384 && nm.params.min_y == massif_core::generate::VANILLA_LIMITS.0 {
                                    tr!("{blocks} blocks, as in Minecraft", blocks = thousands(h))
                                } else if h == massif_core::generate::MAX_LIMITS.1 - nm.params.min_y {
                                    tr!("{blocks} blocks, the most", blocks = thousands(h))
                                } else {
                                    tr!("{blocks} blocks", blocks = thousands(h))
                                };
                                if ui.selectable_label(h == height, name).clicked() {
                                    chosen = Some(h);
                                }
                            }
                        });
                        if let Some(h) = chosen {
                            let min_y = nm.params.min_y;
                            set_height(&mut nm.params, min_y, h);
                        }
                        x += height_w;
                    }
                    Bit::Slot(Slot::Bottom) => {
                        let field = Rect::from_min_size(pos2(x, mid - row_h / 2.0), vec2(bottom_w, row_h));
                        let mut v = nm.params.min_y as i64;
                        let range = massif_core::generate::MAX_LIMITS.0 as i64..=massif_core::generate::VANILLA_LIMITS.0 as i64;
                        if art_number(ui, field, ids.bottom, &mut v, range, 16.0, Some((|v| (v as f64 / 16.0).round() as i32 * 16, tr!("whole sections of 16 blocks"))), &small, ink.text, &pal, Align2::LEFT_CENTER) {
                            set_height(&mut nm.params, v as i32, height);
                        }
                        x += bottom_w;
                    }
                    Bit::Slot(_) => {}
                }
            }
        }
        words(ui, &mut x, dot);
        // The sea: "sea off" until asked for, then "sea at [63]"; its words
        // turn it on and off.
        let sea_x = x;
        let label = if nm.sea { sea_on } else { sea_off };
        let g = ui.painter().layout_no_wrap(label.to_owned(), small.clone(), pal.text);
        let hit = Rect::from_min_size(pos2(x, mid - row_h / 2.0), vec2(g.size().x, row_h));
        let tip = if nm.sea { tr!("Let the land pick its sea level") } else { tr!("Choose the level of the sea") };
        let r = ui.interact(hit, egui::Id::unique("home sea toggle"), Sense::click()).on_hover_text(tip);
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, nm.sea, tr!("Sea level")));
        if r.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let lit = r.hovered() || r.has_focus();
        paint_on_art(ui.painter(), pos2(x, mid - g.size().y / 2.0), g, &pal, Some(if nm.sea { art_weak(&pal) } else { ink.text }));
        underline(ui, hit, &pal, lit, !nm.sea);
        if nm.sea {
            let number = Rect::from_min_size(pos2(hit.right() + 4.0, mid - row_h / 2.0), vec2(sea_number_w, row_h));
            let (bottom, top) = massif_core::generate::build_limits(nm.params.min_y, nm.params.max_y);
            let mut v = nm.params.sea_level as i64;
            art_number(ui, number, ids.sea, &mut v, (bottom + 1) as i64..=(top - 2) as i64, 1.0, None, &small, ink.text, &pal, Align2::LEFT_CENTER);
            nm.params.sea_level = v as i32;
        }
        if r.clicked() {
            nm.sea = !nm.sea;
            if !nm.sea {
                nm.params.sea_level = GenParams::default().sea_level;
            }
        }
        x = sea_x + sea_w;
        if one_line {
            words(ui, &mut x, dot);
            words(ui, &mut x, &rest);
        } else {
            ui.vertical_centered(|ui| art_label(ui, RichText::new(rest).size(SUMMARY).color(art_weak(&pal))));
        }
    }

    fn heightmap_card(&mut self, ui: &mut Ui, action: &mut Option<HomeAction>) {
        let pal = Palette::of(ui);
        let Some(pick) = &mut self.heightmap else {
            // Nothing picked yet: a place to pick one, or to drop it.
            let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 190.0), Sense::click());
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tr!("Choose a height map")));
            let lit = response.hovered();
            dashed_rect(ui.painter(), rect.shrink(1.0), if lit { pal.accent } else { theme::mix(pal.border, pal.text, if pal.high { 0.5 } else { 0.25 }) });
            if lit {
                ui.painter().rect_filled(rect.shrink(2.0), 12, pal.accent.gamma_multiply(0.06));
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            let c = rect.center();
            let painter = ui.painter();
            let line = |text: String, size: f32, ink: Color32, y: f32| {
                let g = painter.layout_no_wrap(text, FontId::proportional(size), ink);
                paint_on_art(painter, pos2(c.x - g.size().x / 2.0, c.y + y - g.size().y / 2.0), g, &pal, None);
            };
            line(theme::glyph(Icon::ImageUp).to_string(), 28.0, if lit { pal.accent } else { art_weak(&pal) }, -28.0);
            line(tr!("Choose a height map").to_owned(), 15.0, pal.text, 10.0);
            line(tr!("16-bit PNG, JPEG, EXR, .r16 or .r32 — or drop one here").to_owned(), 12.0, art_weak(&pal), 32.0);
            if response.clicked() {
                *action = Some(HomeAction::PickHeightmap);
            }
            return;
        };
        name_field(ui, &mut pick.how.name);
        let side = picture_side(ui.available_width(), pick.rows);
        let card = ui.available_rect_before_wrap();
        let left = if side > 0.0 { card.width() - side - GUTTER } else { card.width() };
        let mut rows: Option<Rect> = None;
        ui.vertical(|ui| {
            ui.set_width(left);
            let w = ((left - 76.0 - 8.0) / 2.0).floor();
            let mut row = |ui: &mut Ui, name: &str, add: &mut dyn FnMut(&mut Ui)| {
                let r = setting(ui, name, add);
                rows = Some(rows.map_or(r, |all| all.union(r)));
            };
            let h = &mut pick.how;
            let file = pick.path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let file = shorten(&file, 34);
            row(ui, tr!("File"), &mut |ui| {
                let (_, another) = input_group(ui, "height map file", &mut [Part::Text(&file), Part::Button(Icon::FolderOpen, tr!("Choose another height map"))]);
                if another.is_some() {
                    *action = Some(HomeAction::PickHeightmap);
                }
            });
            row(ui, tr!("Height"), &mut |ui| limits(ui, &mut h.min_y, &mut h.max_y));
            let (bottom, top) = massif_core::generate::build_limits(h.min_y, h.max_y);
            row(ui, tr!("Scale"), &mut |ui| {
                ui.add(Field::new(&mut h.scale, 0.25..=16.0).logarithmic(true).text(tr!("Blocks a pixel")).max_decimals(2).width(w * 2.0 + 6.0));
            });
            row(ui, tr!("Heights"), &mut |ui| {
                ui.add(Field::new(&mut h.low, bottom as f32..=(top - 1) as f32).text(tr!("Black is Y")).max_decimals(0).width(w));
                ui.add(Field::new(&mut h.high, bottom as f32..=(top - 1) as f32).text(tr!("White is Y")).max_decimals(0).width(w));
            });
            row(ui, tr!("Water"), &mut |ui| {
                ui.add(Field::new(&mut h.sea_level, bottom..=top - 1).text(tr!("Level")).width(w));
            });
        });
        if let Some(rows) = rows {
            pick.rows = rows.height();
            let side = side.min(rows.height());
            if side > 0.0
                && let Some(t) = &pick.picture
            {
                let rect = Rect::from_min_size(pos2(card.right() - side, rows.top()), vec2(side, side));
                let size = t.size_vec2();
                let k = (side / size.x).min(side / size.y);
                picture_tile(ui, rect, t.id(), size * k, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)));
                ui.interact(rect, egui::Id::unique("home height map picture"), Sense::hover())
                    .on_hover_text(tr!("{path}\n{width} × {height} pixels", path = pick.path.display(), width = pick.map.width, height = pick.map.height));
            }
        }
        ui.add_space(4.0);
        hairline(ui);
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let (w, d) = (pick.map.width as f32 * pick.how.scale, pick.map.height as f32 * pick.how.scale);
            let mut about = tr!("{width} × {height} pixels  →  {w:.0} × {d:.0} blocks, Y {low:.0} to {high:.0}", width = pick.map.width, height = pick.map.height, low = pick.how.low, high = pick.how.high, w, d);
            if let Some([lo, hi]) = pick.map.range {
                about += &tr!(" · the file's values {low} to {high}", low = format!("{lo:.2}"), high = format!("{hi:.2}"));
            }
            art_label(
                ui,
                RichText::new(about)
                    .size(11.5)
                    .color(art_weak(&pal)),
            );
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                let create = primary(ui, tr!("Create map"), "⏎").on_hover_text(tr!("Enter"));
                let enter = !ui.ctx().egui_wants_keyboard_input() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if create.clicked() || enter {
                    *action = Some(HomeAction::FromHeightmap(pick.map.clone(), pick.how.clone()));
                }
            });
        });
    }

    // ----------------------------------------------------------- backdrop --

    /// The background behind `rect`, on the page's colour, in the style of
    /// the settings (see [`backdrop`]), with nothing between it and the
    /// words: each style is light under the light theme's words and dark
    /// under the dark theme's. Drawn again for each frame of the style's
    /// frames a second while it moves: with the setting on, Reduce motion
    /// off and the window in front; still otherwise, at its first frame or
    /// where it stopped.
    fn paint_backdrop(&mut self, ui: &Ui, rect: Rect) {
        let pal = Palette::of(ui);
        let b = self.background;
        let ink = Ink::over(&b, &pal);
        ui.data_mut(|d| d.insert_temp(egui::Id::unique("home ink"), ink));
        if b.style == backdrop::Style::Solid {
            (self.pond, self.river, self.axolotl) = (None, None, None);
            ui.painter().rect_filled(rect, 0, b.solid.colour(&pal));
            return;
        }
        ui.painter().rect_filled(rect, 0, backdrop_fill(&pal));
        let (now, focused, hidden) = ui.input(|i| {
            let v = i.viewport();
            (i.time, v.focused.unwrap_or(true), v.minimized.unwrap_or(false) || v.occluded.unwrap_or(false))
        });
        let fps = b.style.fps();
        let window = Window { focused, hidden };
        let rate = backdrop_rate(self.animate, self.animate_unfocused, theme::reduce_motion(ui.ctx()), self.wave_time.is_some(), window, fps);
        let frame = match (self.wave_time, rate) {
            (Some(t), _) => (t * fps) as i64,
            (None, Some(_)) => (now * fps) as i64,
            // Where it stopped.
            (None, None) => self.still_frame,
        };
        if rate.is_some() {
            self.still_frame = frame;
        }
        if b.style == backdrop::Style::Pond {
            (self.river, self.axolotl) = (None, None);
            crate::pond::paint(ui, rect, backdrop_fill(&pal), frame, self.pond.get_or_insert_with(Default::default));
        } else if b.style == backdrop::Style::Axolotl {
            (self.pond, self.river) = (None, None);
            crate::axolotl::paint(ui, rect, backdrop_fill(&pal), frame, self.axolotl.get_or_insert_with(Default::default));
        } else {
            (self.pond, self.axolotl) = (None, None);
            crate::river::paint(ui, rect, backdrop_fill(&pal), frame, self.river.get_or_insert_with(Default::default));
        }
        // The next frame, only while it moves: coming back to the window
        // asks for a frame of its own.
        if let Some(rate) = rate {
            let next = ((now * rate).floor() + 1.0) / rate - now;
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(next.clamp(0.005, 1.0 / rate)));
        }
    }

    /// When the recent maps were last changed, read again every few
    /// seconds on a thread of its own.
    fn read_ages(&mut self, ctx: &egui::Context, recent: &[PathBuf]) {
        let now = ctx.input(|i| i.time);
        if let Some(rx) = &self.ages_asked {
            match rx.try_recv() {
                Ok(ages) => {
                    self.ages_asked = None;
                    self.ages = ages.into_iter().collect();
                }
                Err(TryRecvError::Disconnected) => self.ages_asked = None,
                Err(TryRecvError::Empty) => {}
            }
        }
        let unknown = recent.iter().any(|p| !self.ages.contains_key(p));
        if self.ages_asked.is_some() || recent.is_empty() || !(unknown || now - self.ages_at >= 10.0) {
            return;
        }
        self.ages_at = now;
        let paths = recent.to_vec();
        let read = move || paths.into_iter().map(|p| {
            let modified = std::fs::metadata(&p).and_then(|m| m.modified()).ok();
            (p, modified)
        });
        if self.in_frame {
            self.ages = read().collect();
            return;
        }
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        let spawned = std::thread::Builder::new().name("massif recent maps".into()).spawn(move || {
            let _ = tx.send(read().collect());
            ctx.request_repaint();
        });
        if spawned.is_ok() {
            self.ages_asked = Some(rx);
        }
    }
}

/// Where what is written in `area` goes: `content` tall (as last laid
/// out). A new map's prompt sits low, near the window's foot, wide enough
/// for its bar, the background open above it; the height map's settings
/// high in the middle, lifted when they would not fit under the top margin.
fn column_rect(area: Rect, content: f32, low: bool) -> Rect {
    let width = if low { (area.width() - 48.0).clamp(420.0, 1240.0) } else { (area.width() - 96.0).clamp(420.0, 780.0) };
    let mut top = (area.height() * 0.12).max(44.0);
    if low && content > 0.0 {
        top = area.height() - (area.height() * 0.08).max(32.0) - content;
    }
    if content > 0.0 {
        top = top.min(area.height() - 16.0 - content).max(16.0);
    }
    Rect::from_min_max(pos2(area.center().x - width / 2.0, area.top() + top), pos2(area.center().x + width / 2.0, area.bottom() - 16.0))
}

/// The ink of muted words written over the waves: stronger than muted text
/// elsewhere, as the waves show around them.
pub(crate) fn art_weak(pal: &Palette) -> Color32 {
    if pal.high { pal.weak } else { theme::mix(pal.weak, pal.text, 0.4) }
}

/// The ink of words written straight over the background: their colour,
/// their muted colour, and the veil laid softly behind the block of words
/// (see [`paint_veil`]) that keeps them apart from the picture, how much
/// of it. Worked out for each background and theme as it is drawn (see
/// [`Home::paint_backdrop`]).
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Ink {
    pub text: Color32,
    pub weak: Color32,
    veil: Color32,
    strength: f32,
}

impl Ink {
    /// The ink over `background` on the theme of `pal`: deep teal words on
    /// a pale veil over the light theme's pond; white words on a dark one
    /// over the forest by day; the theme's words on a veil of the page's
    /// colour over the rest, none on a plain colour.
    pub(crate) fn over(background: &backdrop::Background, pal: &Palette) -> Self {
        if pal.high {
            return Self { text: pal.text, weak: art_weak(pal), veil: backdrop_fill(pal), strength: 0.85 };
        }
        match background.style {
            backdrop::Style::Pond if !pal.dark => Self { text: Color32::from_rgb(6, 30, 36), weak: Color32::from_rgb(8, 36, 42), veil: Color32::from_rgb(226, 242, 238), strength: 0.52 },
            backdrop::Style::Axolotl if !pal.dark => Self { text: Color32::from_rgb(8, 34, 44), weak: Color32::from_rgb(10, 40, 50), veil: Color32::from_rgb(232, 248, 246), strength: 0.52 },
            backdrop::Style::River if !pal.dark => Self { text: Color32::from_rgb(255, 255, 255), weak: Color32::from_rgb(240, 244, 236), veil: Color32::from_rgb(8, 20, 16), strength: 0.7 },
            backdrop::Style::Solid => Self { text: pal.text, weak: art_weak(pal), veil: background.solid.colour(pal), strength: 0.0 },
            _ => Self { text: pal.text, weak: art_weak(pal), veil: backdrop_fill(pal), strength: 0.3 },
        }
    }

    /// The ink set for this frame, or the page's.
    fn of(ctx: &egui::Context, pal: &Palette) -> Self {
        ctx.data(|d| d.get_temp(egui::Id::unique("home ink"))).unwrap_or(Self { text: pal.text, weak: art_weak(pal), veil: backdrop_fill(pal), strength: 0.0 })
    }

    /// `c`, a colour of the theme's words, in this ink.
    fn map(&self, c: Color32, pal: &Palette) -> Color32 {
        if c == pal.text {
            self.text
        } else if c == art_weak(pal) || c == theme::mix(art_weak(pal), pal.text, 0.3) {
            self.weak
        } else {
            c
        }
    }
}

/// `galley` at `at`, written straight over the background in the ink of
/// [`Ink`] (in `ink`, or in its own colour), a faint soft shadow under it.
fn paint_on_art(painter: &egui::Painter, at: egui::Pos2, galley: Arc<egui::Galley>, pal: &Palette, ink: Option<Color32>) {
    let art = Ink::of(painter.ctx(), pal);
    let own = galley.job.sections.first().map_or(pal.text, |s| s.format.color);
    let colour = art.map(ink.unwrap_or(own), pal);
    if art.strength > 0.0 {
        painter.galley_with_override_text_color(at + vec2(0.0, 1.0), galley.clone(), art.veil.gamma_multiply(0.55));
    }
    painter.galley_with_override_text_color(at, galley, colour);
}

/// Where the veil starts, from the top of the picture: transparent above.
const VEIL_FROM: f32 = 0.47;

/// How much of the ink's veil lies at height `y` of the picture `art`:
/// none down to [`VEIL_FROM`] of its height, then easing in to all of it
/// at its foot.
fn veil_alpha(art: Rect, y: f32, ink: &Ink) -> f32 {
    let top = art.top() + art.height() * VEIL_FROM;
    let t = ((y - top) / (art.bottom() - top)).clamp(0.0, 1.0);
    ink.strength * t * t * (3.0 - 2.0 * t)
}

/// The veil along the foot of the picture `art`, across its whole width:
/// the ink's veil, from nothing at [`VEIL_FROM`] of its height to its
/// strongest at the bottom, in fine steps that show no band.
fn veil(art: Rect, ink: &Ink) -> egui::Shape {
    if ink.strength <= 0.0 {
        return egui::Shape::Noop;
    }
    let steps = 48;
    let top = art.top() + art.height() * VEIL_FROM;
    let mut mesh = egui::Mesh::default();
    for i in 0..=steps {
        let y = top + (art.bottom() - top) * i as f32 / steps as f32;
        let c = ink.veil.gamma_multiply(veil_alpha(art, y, ink));
        mesh.colored_vertex(pos2(art.left(), y), c);
        mesh.colored_vertex(pos2(art.right(), y), c);
        if i > 0 {
            let k = 2 * i as u32;
            mesh.add_triangle(k - 2, k - 1, k);
            mesh.add_triangle(k - 1, k + 1, k);
        }
    }
    egui::Shape::mesh(mesh)
}

/// Words written straight over the waves (see [`paint_on_art`]).
fn art_label(ui: &mut Ui, text: RichText) -> Response {
    let pal = Palette::of(ui);
    let words = text.text().to_owned();
    let galley = egui::WidgetText::from(text).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Body);
    let (rect, response) = ui.allocate_exact_size(galley.size(), Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &words));
    paint_on_art(ui.painter(), rect.min, galley, &pal, None);
    response
}

/// The name of the new map: large, frameless, a hairline under it across
/// the card.
fn name_field(ui: &mut Ui, name: &mut String) {
    let pal = Palette::of(ui);
    ui.add(
        egui::TextEdit::singleline(name)
            .hint_text(RichText::new(tr!("Name your map")).color(art_weak(&pal)))
            .font(FontId::proportional(17.0))
            .frame(egui::Frame::NONE)
            .desired_width(f32::INFINITY),
    );
    ui.add_space(8.0);
    hairline(ui);
    ui.add_space(14.0);
}

/// A hairline across `ui`, where its cursor is.
fn hairline(ui: &mut Ui) {
    let pal = Palette::of(ui);
    let r = ui.available_rect_before_wrap();
    let ink = if pal.high { pal.border } else { theme::mix(pal.border, pal.text, 0.12) };
    ui.painter().hline(r.x_range(), r.top(), Stroke::new(1.0, ink));
}

/// The side of the picture beside the settings, in a card `width` wide: as
/// tall as the settings, less when they would not fit beside it, none on a
/// narrow window.
fn picture_side(width: f32, rows: f32) -> f32 {
    let side = rows.min(width - GUTTER - MIN_SETTINGS).floor();
    if side < 120.0 { 0.0 } else { side }
}

/// A picture beside the settings: a tile of the well's colour with a line
/// inside its edge, the picture in its middle at `shown` size (its
/// proportions kept), `uv` of its texture.
fn picture_tile(ui: &Ui, rect: Rect, texture: egui::TextureId, shown: egui::Vec2, uv: Rect) {
    let pal = Palette::of(ui);
    let r = theme::CARD_RADIUS;
    let painter = ui.painter();
    painter.rect_filled(rect, r, pal.well());
    let image = Rect::from_center_size(rect.center(), shown);
    painter.add(egui::epaint::RectShape::filled(image, r, Color32::WHITE).with_texture(texture, uv));
    let edge = if pal.high { pal.control_border() } else if pal.dark { Color32::from_white_alpha(26) } else { Color32::from_black_alpha(34) };
    painter.rect_stroke(rect, r, Stroke::new(1.0, edge), StrokeKind::Inside);
}

/// `s`, cut to `n` characters with an ellipsis in its middle.
fn shorten(s: &str, n: usize) -> String {
    let count = s.chars().count();
    if count <= n {
        return s.to_owned();
    }
    let head: String = s.chars().take(n / 2).collect();
    let tail: String = s.chars().skip(count - (n - n / 2 - 1)).collect();
    format!("{head}…{tail}")
}

// ---------------------------------------------------------------- parts --

fn sidebar_fill(pal: &Palette) -> Color32 {
    if pal.dark { Color32::from_rgb(14, 15, 17) } else { Color32::from_rgb(241, 241, 243) }
}

pub(crate) fn backdrop_fill(pal: &Palette) -> Color32 {
    if pal.dark { Color32::from_rgb(8, 8, 9) } else { Color32::from_rgb(248, 248, 249) }
}

/// An entry of the sidebar.
fn nav(ui: &mut Ui, icon: Icon, label: &str, selected: bool) -> Response {
    let pal = Palette::of(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, label));
    if selected || response.hovered() {
        let fill = if selected { theme::mix(sidebar_fill(&pal), pal.text, 0.08) } else { theme::mix(sidebar_fill(&pal), pal.text, 0.05) };
        ui.painter().rect_filled(rect, 8, fill);
    }
    let ink = if selected { pal.text } else { theme::mix(pal.text, pal.weak, 0.35) };
    ui.painter().text(
        rect.left_center() + vec2(12.0, 0.0),
        Align2::LEFT_CENTER,
        theme::glyph(icon).to_string(),
        FontId::proportional(14.0),
        if selected { pal.accent } else { pal.weak },
    );
    ui.painter().text(rect.left_center() + vec2(36.0, 0.0), Align2::LEFT_CENTER, label, FontId::proportional(13.0), ink);
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response
}

/// The sidebar's word that a newer version is out: an entry as the others,
/// its icon and words in the accent.
fn update_nav(ui: &mut Ui, version: &str) -> Response {
    let pal = Palette::of(ui);
    let label = tr!("Massif {version} is out", version);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
    let fill = if response.hovered() { theme::mix(sidebar_fill(&pal), pal.accent, 0.16) } else { theme::mix(sidebar_fill(&pal), pal.accent, 0.10) };
    ui.painter().rect_filled(rect, 8, fill);
    ui.painter().text(rect.left_center() + vec2(12.0, 0.0), Align2::LEFT_CENTER, theme::glyph(Icon::CircleArrowUp).to_string(), FontId::proportional(14.0), pal.accent);
    ui.painter().text(rect.left_center() + vec2(36.0, 0.0), Align2::LEFT_CENTER, label, FontId::proportional(13.0), pal.text);
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response
}

/// A map of the list of recent ones: its name, and how long ago it changed.
/// A recent map, `modified` when it was last changed as read so far
/// (`Some(None)`: it is not there).
fn recent_row(ui: &mut Ui, path: &Path, modified: Option<Option<SystemTime>>) -> Response {
    let pal = Palette::of(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &stem));
    if response.hovered() {
        ui.painter().rect_filled(rect, 8, theme::mix(sidebar_fill(&pal), pal.text, 0.05));
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let (age, ink) = match modified {
        Some(Some(t)) => (ago(t), theme::mix(pal.text, pal.weak, 0.2)),
        Some(None) => ("missing".to_owned(), pal.weak),
        None => (String::new(), theme::mix(pal.text, pal.weak, 0.2)),
    };
    let world = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("world"));
    ui.painter().text(
        rect.left_center() + vec2(12.0, 0.0),
        Align2::LEFT_CENTER,
        theme::glyph(if world { Icon::Import } else { Icon::Map }).to_string(),
        FontId::proportional(12.5),
        pal.weak,
    );
    let font = FontId::proportional(13.0);
    let room = rect.width() - 36.0 - 44.0;
    let name = fit_with_ellipsis(&stem, room, |s| ui.painter().layout_no_wrap(s.to_owned(), font.clone(), ink).size().x);
    ui.painter().text(rect.left_center() + vec2(34.0, 0.0), Align2::LEFT_CENTER, name, font, ink);
    ui.painter().text(rect.right_center() - vec2(10.0, 0.0), Align2::RIGHT_CENTER, age, FontId::proportional(11.5), pal.weak);
    response.on_hover_text(path.display().to_string())
}

/// `text` cut to fit in `room` as `width` measures it, with an ellipsis:
/// as many of its letters as fit, never fewer than three. A few
/// measures, whatever the text and the room: the loop it replaces took
/// the ellipsis it had just added off again, and never ended on a name too
/// long for the side bar (Massif 0.3.1 to 0.6.0, a window that did not
/// answer at its first frame).
fn fit_with_ellipsis(text: &str, room: f32, width: impl Fn(&str) -> f32) -> String {
    if width(text) <= room {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let cut = |k: usize| format!("{}…", chars[..k].iter().collect::<String>().trim_end());
    // The longest cut that fits, by halves: `lo` fits (or is the least
    // allowed), `hi` does not.
    let (mut lo, mut hi) = (3.min(chars.len()), chars.len());
    while lo + 1 < hi {
        let mid = (lo + hi) / 2;
        if width(&cut(mid)) <= room {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    cut(lo)
}

impl Home {
    /// The sample maps, one row each: a picture of the land, its name, its
    /// size. Their pictures are drawn once, on a thread of their own (in
    /// the frame for tests).
    fn sample_rows(&mut self, ui: &mut Ui, action: &mut Option<HomeAction>) {
        if let Some(rx) = &self.sample_drawing {
            loop {
                match rx.try_recv() {
                    Ok((t, image)) => {
                        let texture = ui.ctx().load_texture(format!("sample {t:?}"), image, egui::TextureOptions::LINEAR);
                        self.sample_pictures.insert(t, texture);
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        self.sample_drawing = None;
                        break;
                    }
                }
            }
        }
        if self.sample_pictures.len() < SAMPLES.len() && self.sample_drawing.is_none() {
            let (tx, rx) = channel();
            let reg = self.new_map.registry.clone();
            let sea = self.new_map.params.sea_level as f32;
            let ctx = ui.ctx().clone();
            let draw = move || {
                for t in SAMPLES {
                    let side = SAMPLE_SIDE as f64;
                    let extent = massif_core::graph::Extent { x0: -side / 2.0, z0: -side / 2.0, size: side, n: 64 };
                    let image = crate::graph_kit::template_picture(t, &reg, sea, &extent, None).unwrap_or_else(|| egui::ColorImage::filled([1, 1], Color32::GRAY));
                    if tx.send((t, image)).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
            };
            if self.in_frame {
                draw();
                self.sample_drawing = Some(rx);
                return self.sample_rows(ui, action);
            }
            if std::thread::Builder::new().name("massif home samples".into()).spawn(|| crate::jobs::in_loading_pool(draw)).is_ok() {
                self.sample_drawing = Some(rx);
            }
        }
        for t in SAMPLES {
            if sample_row(ui, t, self.sample_pictures.get(&t)).clicked() {
                *action = Some(HomeAction::Sample(t));
            }
        }
    }
}

/// A sample map to open: its picture in a small rounded tile, its name and
/// its size.
fn sample_row(ui: &mut Ui, t: Template, picture: Option<&TextureHandle>) -> Response {
    let pal = Palette::of(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, crate::i18n::tr_name(t.label())));
    if response.hovered() {
        ui.painter().rect_filled(rect, theme::TILE_RADIUS, theme::mix(sidebar_fill(&pal), pal.text, 0.05));
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let tile = Rect::from_center_size(rect.left_center() + vec2(19.0, 0.0), vec2(22.0, 22.0));
    match picture {
        Some(p) => {
            egui::Image::new((p.id(), tile.size())).corner_radius(theme::TILE_RADIUS / 2).paint_at(ui, tile);
            ui.painter().rect_stroke(tile, theme::TILE_RADIUS / 2, Stroke::new(1.0, pal.border), StrokeKind::Inside);
        }
        None => {
            ui.painter().rect_filled(tile, theme::TILE_RADIUS / 2, theme::mix(sidebar_fill(&pal), pal.text, 0.06));
        }
    }
    let ink = theme::mix(pal.text, pal.weak, 0.2);
    ui.painter().text(rect.left_center() + vec2(40.0, 0.0), Align2::LEFT_CENTER, crate::i18n::tr_name(t.label()), FontId::proportional(13.0), ink);
    ui.painter().text(rect.right_center() - vec2(10.0, 0.0), Align2::RIGHT_CENTER, format!("{SAMPLE_SIDE}²"), FontId::proportional(11.5), pal.weak);
    response.on_hover_text(crate::i18n::tr_name(t.description()))
}

/// What the list of recent maps shows while it is empty.
fn empty_state(ui: &mut Ui) {
    let pal = Palette::of(ui);
    ui.add_space(14.0);
    ui.vertical_centered(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
        ui.painter().circle(rect.center(), 21.0, theme::mix(sidebar_fill(&pal), pal.text, 0.05), Stroke::new(1.0, pal.border));
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, theme::glyph(Icon::Map).to_string(), FontId::proportional(17.0), pal.weak);
        ui.add_space(8.0);
        ui.label(RichText::new(tr!("No maps yet")).medium().size(13.0));
        ui.add_space(2.0);
        ui.label(RichText::new(tr!("The maps you make or open show up here.")).size(11.5).color(pal.weak));
    });
}

/// How long ago `t` was, shortly: 5m, 3h, 2d, 1w, 4mo, 1y.
fn ago(t: std::time::SystemTime) -> String {
    let s = std::time::SystemTime::now().duration_since(t).map_or(0, |d| d.as_secs());
    match s {
        0..60 => tr!("now").into(),
        60..3_600 => tr!("{n}m", n = s / 60),
        3_600..86_400 => tr!("{n}h", n = s / 3_600),
        86_400..604_800 => tr!("{n}d", n = s / 86_400),
        604_800..2_592_000 => tr!("{n}w", n = s / 604_800),
        2_592_000..31_536_000 => tr!("{n}mo", n = s / 2_592_000),
        _ => tr!("{n}y", n = s / 31_536_000),
    }
}

/// The sides a new map may have, in blocks.
const MAP_SIDES: std::ops::RangeInclusive<i32> = 128..=65536;
/// The sides it may have with Settings ▸ Experimental ▸ Larger maps on.
pub(crate) const LARGE_MAP_SIDES: std::ops::RangeInclusive<i32> = 128..=262_144;

/// A side of a map made whole tiles: the nearest multiple of 128 blocks
/// (the field keeps it within the sides allowed).
fn whole_tiles(v: i32) -> i32 {
    ((v as f64 / 128.0).round() as i32 * 128).clamp(*LARGE_MAP_SIDES.start(), *LARGE_MAP_SIDES.end())
}

/// What a tile of a new map takes in memory, compressed (measured on
/// generated maps: a 44,544 × 33,536 one saved is 1 GB for 91,176 tiles).
const TILE_BYTES: u64 = 12_000;

/// A number with its thousands apart: 131,072.
pub(crate) fn thousands(n: i32) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (k, c) in digits.chars().enumerate() {
        if k > 0 && (digits.len() - k).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

/// What to say under the size of a new map wider than 65,536 blocks a
/// side: that it is experimental, and the memory it takes against the
/// computer's (`ram`); true when it is more than the computer can spare.
fn size_warning(width: i32, depth: i32, ram: Option<u64>) -> Option<(String, bool)> {
    if width.max(depth) <= *MAP_SIDES.end() {
        return None;
    }
    let tiles = (width / 128) as u64 * (depth / 128) as u64;
    let needs = tiles * TILE_BYTES;
    let size = crate::panels::human(needs);
    Some(match ram {
        Some(ram) if needs > ram / 2 => (tr!("Experimental: a map this large takes about {size} of memory, more than this computer's {ram} can spare. Massif may slow to a crawl or close.", size, ram = crate::panels::human(ram)), true),
        _ => (tr!("Experimental: a map this large takes about {size} of memory, minutes to make, and the editor is slower over it.", size), false),
    })
}

/// A setting of the new map: its name on the left (written on the
/// picture), its controls after. Where the row is.
fn setting(ui: &mut Ui, name: &str, add: &mut dyn FnMut(&mut Ui)) -> Rect {
    let pal = Palette::of(ui);
    let rect = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
            let (rect, response) = ui.allocate_exact_size(vec2(70.0, ROW_H), Sense::hover());
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, name));
            let g = ui.painter().layout_no_wrap(name.to_owned(), FontId::proportional(12.5), theme::mix(art_weak(&pal), pal.text, 0.3));
            paint_on_art(ui.painter(), pos2(rect.left(), rect.center().y - g.size().y / 2.0), g, &pal, None);
            add(ui);
        })
        .response
        .rect;
    ui.add_space(8.0);
    rect
}

/// The build limits of a new map: the top among Minecraft's own and taller
/// ones, the bottom as deep as it may go.
fn limits(ui: &mut Ui, min_y: &mut i32, max_y: &mut i32) {
    const TOPS: [i32; 4] = [320, 512, 1024, 2032];
    let on = TOPS.map(|t| *max_y == t);
    if let Some(k) = button_group(ui, "build limits", &["320", "512", "1024", "2032"], &on) {
        *max_y = TOPS[k];
    }
    let mut bottom = *min_y;
    input_group(ui, "build bottom", &mut [Part::Text(tr!("from Y")), Part::Snapped(&mut bottom, -2032..=-64, 16.0, |v| (v as f64 / 16.0).round() as i32 * 16, tr!("whole sections of 16 blocks"))]);
    let (b, t) = massif_core::generate::build_limits(bottom, *max_y);
    *min_y = b;
    *max_y = t;
}

/// The main button: filled with the accent colour, its key after it.
fn primary(ui: &mut Ui, text: &str, key: &str) -> Response {
    let (rect, _) = ui.allocate_exact_size(primary_size(ui, text, key), Sense::hover());
    primary_in(ui, rect, text, key)
}

/// The size of [`primary`]'s button.
fn primary_size(ui: &Ui, text: &str, key: &str) -> egui::Vec2 {
    let w = |s: &str, size: f32| ui.painter().layout_no_wrap(s.to_owned(), FontId::proportional(size), Color32::WHITE).size().x;
    vec2(w(text, 13.5) + w(key, 12.0) + 42.0, 34.0)
}

/// [`primary`]'s button in `rect`.
fn primary_in(ui: &mut Ui, rect: Rect, text: &str, key: &str) -> Response {
    let accent = theme::accent();
    // Dark ink on light accents, white on dark ones.
    let light = 0.2126 * accent.r() as f32 + 0.7152 * accent.g() as f32 + 0.0722 * accent.b() as f32 > 150.0;
    let ink = if light { Color32::from_rgb(18, 14, 10) } else { Color32::WHITE };
    let label = ui.painter().layout_no_wrap(text.to_owned(), FontId::proportional(13.5), ink);
    let hint = ui.painter().layout_no_wrap(key.to_owned(), FontId::proportional(12.0), ink.gamma_multiply(0.6));
    let response = ui.interact(rect, egui::Id::unique(("home primary", text)), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, text));
    let fill = if response.hovered() { theme::mix(accent, Color32::WHITE, 0.12) } else { accent };
    ui.painter().rect_filled(rect, theme::PILL, fill);
    let y = rect.center().y;
    ui.painter().galley(pos2(rect.min.x + 18.0, y - label.size().y / 2.0), label, ink);
    ui.painter().galley(pos2(rect.max.x - 16.0 - hint.size().x, y - hint.size().y / 2.0), hint, ink);
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response
}

/// Links in a row, centred: an icon and a name each, written on the
/// picture; hovered, the name underlined and what it opens said.
fn link_row(ui: &mut Ui, links: &[(Icon, &str, &str, HomeAction)]) -> Option<HomeAction> {
    let pal = Palette::of(ui);
    let font = FontId::proportional(12.5);
    let (gap, icon_gap) = (22.0, 6.0);
    let parts: Vec<_> = links
        .iter()
        .map(|(icon, name, _, _)| {
            (
                ui.painter().layout_no_wrap(theme::glyph(*icon).to_string(), font.clone(), pal.weak),
                ui.painter().layout_no_wrap((*name).to_owned(), font.clone(), pal.text),
            )
        })
        .collect();
    let widths: Vec<f32> = parts.iter().map(|(i, n)| i.size().x + icon_gap + n.size().x).collect();
    // As many links a line as the room takes, each line centred: in a narrow
    // window, in a long language or a wide typeface, the last ones go to a
    // line of their own rather than past the window's edge.
    let room = ui.available_width();
    let mut lines: Vec<std::ops::Range<usize>> = Vec::new();
    let (mut start, mut taken) = (0, 0.0);
    for (k, w) in widths.iter().enumerate() {
        if k > start && taken + gap + w > room {
            lines.push(start..k);
            (start, taken) = (k, *w);
        } else {
            taken += if k > start { gap + w } else { *w };
        }
    }
    lines.push(start..widths.len());
    let mut chosen = None;
    for line in lines {
        let total = widths[line.clone()].iter().sum::<f32>() + gap * (line.len().saturating_sub(1)) as f32;
        let (row, _) = ui.allocate_exact_size(vec2(room, 22.0), Sense::hover());
        let mut x = row.center().x - total / 2.0;
        for k in line {
            let ((_, name, tip, act), (icon, label), w) = (&links[k], &parts[k], widths[k]);
            let h = icon.size().y.max(label.size().y);
            let rect = Rect::from_min_size(pos2(x, row.center().y - h / 2.0), vec2(w, h));
            let response = ui.interact(rect.expand(4.0), egui::Id::unique(("home link", k)), Sense::click()).on_hover_text(*tip);
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, *name));
            let hovered = response.hovered();
            let painter = ui.painter();
            let icon_at = pos2(x, row.center().y - icon.size().y / 2.0);
            let at = pos2(x + icon.size().x + icon_gap, row.center().y - label.size().y / 2.0);
            let label_size = label.size();
            paint_on_art(painter, icon_at, icon.clone(), &pal, Some(if hovered { pal.accent } else { art_weak(&pal) }));
            paint_on_art(painter, at, label.clone(), &pal, Some(pal.text));
            if hovered || pal.high {
                let y = (at.y + label_size.y - 1.5).round() + 0.5;
                painter.hline(at.x..=at.x + label_size.x, y, Stroke::new(3.0, backdrop_fill(&pal).gamma_multiply(0.6)));
                painter.hline(at.x..=at.x + label_size.x, y, Stroke::new(1.0, pal.text));
            }
            if hovered {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if response.clicked() {
                chosen = Some(act.clone());
            }
            x += w + gap;
        }
    }
    chosen
}

/// A rectangle with rounded corners drawn in dashes.
fn dashed_rect(painter: &egui::Painter, rect: Rect, color: Color32) {
    let r = 12.0;
    let mut points = Vec::new();
    let corners = [
        (pos2(rect.max.x - r, rect.min.y + r), -90.0f32),
        (pos2(rect.max.x - r, rect.max.y - r), 0.0),
        (pos2(rect.min.x + r, rect.max.y - r), 90.0),
        (pos2(rect.min.x + r, rect.min.y + r), 180.0),
    ];
    for (c, start) in corners {
        for k in 0..=8 {
            let a = (start + k as f32 * 90.0 / 8.0).to_radians();
            points.push(c + vec2(a.cos(), a.sin()) * r);
        }
    }
    points.push(points[0]);
    painter.add(egui::Shape::dashed_line(&points, Stroke::new(1.3, color), 6.0, 5.0));
}

// ----------------------------------------------------------- sentence --

/// The size of the new map's sentence, of the line under it, the room of
/// the chain between the sides and of a menu's chevron (at full size).
const SENTENCE: f32 = 24.0;
/// The home screen's title, a little larger than the sentence.
const TITLE: f32 = 27.0;
const SUMMARY: f32 = 12.5;
const LINK_W: f32 = 32.0;
const CHEVRON_W: f32 = 20.0;

/// A field of the sentence.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Slot {
    Size,
    Height,
    Bottom,
    Terrain,
    Blocks,
}

/// A word of the sentence, or one of its fields.
#[derive(Debug, Clone, PartialEq)]
enum Bit {
    Word(String),
    Slot(Slot),
}

/// The fields' ids, kept in memory while a number is typed.
struct SentenceIds {
    width: egui::Id,
    depth: egui::Id,
    bottom: egui::Id,
    sea: egui::Id,
}

impl SentenceIds {
    fn new() -> Self {
        Self {
            width: egui::Id::unique("home size width"),
            depth: egui::Id::unique("home size depth"),
            bottom: egui::Id::unique("home bottom"),
            sea: egui::Id::unique("home sea level"),
        }
    }
}

/// A sentence of the language shown, `{name}` where a field goes, in
/// chunks that a line does not break inside: its words, a field with the
/// punctuation written against it ("{bottom},").
fn sentence(text: &str) -> Vec<Vec<Bit>> {
    text.split_whitespace()
        .map(|word| {
            let mut bits = Vec::new();
            let mut rest = word;
            while let Some(open) = rest.find('{') {
                let Some(close) = rest[open..].find('}').map(|c| open + c) else { break };
                if open > 0 {
                    bits.push(Bit::Word(rest[..open].to_owned()));
                }
                let slot = match &rest[open + 1..close] {
                    "size" => Some(Slot::Size),
                    "height" => Some(Slot::Height),
                    "bottom" => Some(Slot::Bottom),
                    "terrain" => Some(Slot::Terrain),
                    "blocks" => Some(Slot::Blocks),
                    _ => None,
                };
                match slot {
                    Some(s) => bits.push(Bit::Slot(s)),
                    None => bits.push(Bit::Word(rest[open..=close].to_owned())),
                }
                rest = &rest[close + 1..];
            }
            if !rest.is_empty() {
                bits.push(Bit::Word(rest.to_owned()));
            }
            bits
        })
        .collect()
}

/// A chunk that starts on a comma, a full stop, a colon or a semicolon
/// written against the chunk before it, as a clause added after a field.
fn glue_leading_punctuation(chunks: &mut Vec<Vec<Bit>>) {
    let mut k = 1;
    while k < chunks.len() {
        if let Some(Bit::Word(w)) = chunks[k].first()
            && w.starts_with([',', '.', ';', ':'])
        {
            let chunk = chunks.remove(k);
            chunks[k - 1].extend(chunk);
        } else {
            k += 1;
        }
    }
}

/// The heights a world may have from `min_y`: the least (its top at
/// Minecraft's own, 320), 384, 512, 1,024 and 2,048 blocks where they fit,
/// and the most (its top at 2,032).
fn height_choices(min_y: i32) -> Vec<i32> {
    let (least, most) = (massif_core::generate::VANILLA_LIMITS.1 - min_y, massif_core::generate::MAX_LIMITS.1 - min_y);
    let mut all: Vec<i32> = std::iter::once(least).chain([384, 512, 1024, 2048].into_iter().filter(|h| *h > least && *h < most)).chain(std::iter::once(most)).collect();
    all.dedup();
    all
}

/// The build limits of `p` from `min_y`, `height` tall where they may be.
fn set_height(p: &mut GenParams, min_y: i32, height: i32) {
    let top = (min_y + height).clamp(massif_core::generate::VANILLA_LIMITS.1, massif_core::generate::MAX_LIMITS.1);
    (p.min_y, p.max_y) = massif_core::generate::build_limits(min_y, top);
}

/// The thin accent line under a value of the sentence, across its whole
/// field: brighter pointed at, dotted where it is a word to click.
fn underline(ui: &Ui, field: Rect, pal: &Palette, lit: bool, dotted: bool) {
    let y = (field.center().y + field.height() * 0.3).round() + 0.5;
    let colour = if lit { pal.accent } else { pal.accent.gamma_multiply(0.75) };
    let stroke = Stroke::new(if lit { 1.5 } else { 1.0 }, colour);
    if dotted {
        let mut x = field.left();
        while x < field.right() {
            ui.painter().hline(x..=(x + 2.0).min(field.right()), y, stroke);
            x += 4.0;
        }
    } else {
        ui.painter().hline(field.left()..=field.right(), y, stroke);
    }
}

/// A number of the sentence in `field`, typed or dragged in place (see
/// [`crate::widgets::number_in`]): written on the picture in `ink`, a soft
/// surface under it only while typed.
#[allow(clippy::too_many_arguments)]
fn art_number(ui: &mut Ui, field: Rect, id: egui::Id, value: &mut i64, range: std::ops::RangeInclusive<i64>, speed: f64, snap: Option<crate::widgets::Snap<'_>>, font: &FontId, ink: Color32, pal: &Palette, align: Align2) -> bool {
    let typing = ui.data(|d| d.get_temp::<String>(id).is_some());
    if typing {
        let fill = if pal.dark { theme::mix(pal.panel, Color32::WHITE, 0.04) } else { pal.panel };
        ui.painter().rect_filled(field.shrink2(vec2(-6.0, field.height() * 0.12)), theme::MIN_RADIUS, fill);
    }
    let changed = crate::widgets::number_in_ink(ui, field, id, value, range, speed, snap, align, font.clone(), Some(Color32::TRANSPARENT));
    if !ui.data(|d| d.get_temp::<String>(id).is_some()) {
        let lit = ui.rect_contains_pointer(field);
        let g = ui.painter().layout_no_wrap(value.to_string(), font.clone(), ink);
        let text = align.align_size_within_rect(g.size(), field);
        paint_on_art(ui.painter(), text.min, g, pal, Some(ink));
        underline(ui, Rect::from_min_max(pos2(text.left() - 1.0, field.top()), pos2(text.right() + 1.0, field.bottom())), pal, lit, false);
    }
    changed
}

/// A value of the sentence in `field` that opens a menu: written on the
/// picture in `ink`, cut short if too long, a chevron at its end; a select
/// to assistive technologies, its value `label`.
#[allow(clippy::too_many_arguments)]
fn art_menu(ui: &mut Ui, field: Rect, id: &str, label: &str, font: &FontId, ink: Color32, pal: &Palette, menu: impl FnOnce(&mut Ui)) {
    let response = ui.interact(field, egui::Id::unique(id), Sense::click());
    response.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(egui::Role::ComboBox, true, label);
        info.current_text_value = Some(label.to_owned());
        info
    });
    let lit = response.hovered() || response.has_focus() || egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&response));
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let s = (font.size * 0.2).max(2.5);
    let room = field.width() - 3.6 * s;
    let text = fit_with_ellipsis(label, room, |t| ui.painter().layout_no_wrap(t.to_owned(), font.clone(), ink).size().x);
    let g = ui.painter().layout_no_wrap(text, font.clone(), ink);
    paint_on_art(ui.painter(), pos2(field.left(), field.center().y - g.size().y / 2.0), g, pal, Some(ink));
    let c = pos2(field.right() - 1.5 * s, field.center().y + 0.1 * s);
    let colour = if lit { pal.accent } else { ink.gamma_multiply(0.8) };
    ui.painter().line(vec![c + vec2(-s, -s * 0.45), c + vec2(0.0, s * 0.55), c + vec2(s, -s * 0.45)], Stroke::new(1.5, colour));
    underline(ui, field, pal, lit, false);
    egui::Popup::menu(&response).style(egui::style::StyleModifier::from(crate::widgets::menu_rows)).width(field.width().max(200.0)).show(|ui| {
        egui::ScrollArea::vertical().max_height(380.0).show(ui, menu);
    });
}

/// A seed from the clock.
pub fn random_seed() -> i64 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0) as u64;
    let mut x = nanos ^ 0x9e37_79b9_7f4a_7c15;
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
    x ^= x >> 33;
    (x >> 16) as i64
}

/// A seed typed in: a number, or any text (as Minecraft takes it).
pub fn parse_seed(text: &str) -> i64 {
    let t = text.trim();
    if let Ok(n) = t.parse::<i64>() {
        return n;
    }
    // Java's String.hashCode.
    t.encode_utf16().fold(0i32, |h, c| h.wrapping_mul(31).wrapping_add(c as i32)) as i64
}

/// What the window shows of the home screen this frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Window {
    /// It is the window in front.
    pub focused: bool,
    /// Minimised, or wholly covered: nothing drawn would be seen.
    pub hidden: bool,
}

/// How many frames a second the backdrop moves at, or `None` when it stands
/// still: with Animate the background on and Reduce motion off, at its own
/// `fps` while the window is in front and, with Animate in the background
/// on, at most [`BACKGROUND_FPS`] while another window is; never while the
/// window is minimised or covered, nor while a test sets the frame.
pub fn backdrop_rate(animate: bool, unfocused: bool, reduced: bool, set_frame: bool, window: Window, fps: f64) -> Option<f64> {
    if !animate || reduced || set_frame || window.hidden || fps <= 0.0 {
        None
    } else if window.focused {
        Some(fps)
    } else if unfocused {
        Some(fps.min(BACKGROUND_FPS))
    } else {
        None
    }
}

/// The most frames a second the backdrop draws while another window is in
/// front.
pub const BACKGROUND_FPS: f64 = 30.0;

#[cfg(test)]
mod backdrop_tests {
    use super::*;

    #[test]
    fn the_backdrop_moves_behind_another_window_only_when_asked() {
        let front = Window { focused: true, hidden: false };
        let behind = Window { focused: false, hidden: false };
        let hidden = Window { focused: false, hidden: true };
        // In front: its own frames a second, whether or not it may move behind.
        assert_eq!(backdrop_rate(true, false, false, false, front, 30.0), Some(30.0));
        assert_eq!(backdrop_rate(true, true, false, false, front, 12.0), Some(12.0));
        // Behind another window: still unless Animate in the background is on, then at most 30.
        assert_eq!(backdrop_rate(true, false, false, false, behind, 30.0), None);
        assert_eq!(backdrop_rate(true, true, false, false, behind, 30.0), Some(30.0));
        assert_eq!(backdrop_rate(true, true, false, false, behind, 60.0), Some(BACKGROUND_FPS));
        assert_eq!(backdrop_rate(true, true, false, false, behind, 12.0), Some(12.0));
        // Minimised or covered, Reduce motion, the setting off, a frame set by a test or a still style: still.
        assert_eq!(backdrop_rate(true, true, false, false, hidden, 30.0), None);
        assert_eq!(backdrop_rate(true, true, true, false, behind, 30.0), None);
        assert_eq!(backdrop_rate(true, true, true, false, front, 30.0), None);
        assert_eq!(backdrop_rate(false, true, false, false, behind, 30.0), None);
        assert_eq!(backdrop_rate(true, true, false, true, behind, 30.0), None);
        assert_eq!(backdrop_rate(true, true, false, false, front, 0.0), None);
    }

    /// Every thread of rayon's global pool held until the guard is dropped
    /// (or, at the latest, after `most`), as a slow load in it would.
    pub(crate) struct BusyPool(Arc<std::sync::atomic::AtomicBool>);

    impl BusyPool {
        pub(crate) fn hold(most: std::time::Duration) -> Self {
            use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
            let free = Arc::new(AtomicBool::new(false));
            let held = Arc::new(AtomicUsize::new(0));
            let threads = rayon::current_num_threads();
            for _ in 0..threads {
                let (free, held) = (free.clone(), held.clone());
                rayon::spawn(move || {
                    held.fetch_add(1, Ordering::SeqCst);
                    let until = std::time::Instant::now() + most;
                    while !free.load(Ordering::SeqCst) && std::time::Instant::now() < until {
                        std::thread::sleep(std::time::Duration::from_millis(5));
                    }
                });
            }
            let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
            while held.load(Ordering::SeqCst) < threads && std::time::Instant::now() < until {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            Self(free)
        }
    }

    impl Drop for BusyPool {
        fn drop(&mut self) {
            self.0.store(true, std::sync::atomic::Ordering::SeqCst);
        }
    }

    /// The home screen's first frame waits on no work of rayon's global
    /// pool, which slow loads may hold (0.5.1 waited there for minutes on a
    /// slow computer with many WorldPainter brushes): its picture and the
    /// new map's preview come later, from threads of their own, as do the
    /// A name cut to fit takes letters off, and ends whatever the room: the
    /// loop before took off the ellipsis it had just added, and never ended.
    #[test]
    fn a_long_name_is_cut_and_the_cut_ends() {
        let width = |s: &str| s.chars().count() as f32 * 7.0;
        assert_eq!(fit_with_ellipsis("Alps", 100.0, width), "Alps");
        let cut = fit_with_ellipsis("Mein riesiges Königreich mit Bergen und Flüssen", 140.0, width);
        assert!(cut.ends_with('…') && width(&cut) <= 140.0 && cut.chars().count() == 20, "{cut}");
        assert!(cut.starts_with("Mein riesiges"), "{cut}");
        // No room at all: the least, at once.
        assert_eq!(fit_with_ellipsis("Northern Isles", 0.0, width), "Nor…");
        assert_eq!(fit_with_ellipsis("ab", -5.0, width), "ab…");
        let long: String = "x".repeat(100_000);
        assert!(fit_with_ellipsis(&long, 300.0, width).chars().count() <= 43);
    }

    /// The home screen's side bar draws its recent maps whatever they are:
    /// names too long for it (Zumonym's start stayed for ever at "the side
    /// bar and the recent maps" in 0.6.0), Windows paths with drive letters,
    /// backslashes and shares, letters beyond ASCII, a folder, a file not
    /// there, no list at all; in a window from the smallest to a large one,
    /// at the scales Windows offers, in German. A frame that does not end is
    /// a failure here, not a test that hangs.
    #[test]
    fn the_side_bar_draws_any_recent_maps() {
        let dir = std::env::temp_dir().join(format!("massif-recent-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("a folder.massif")).unwrap();
        let lists: Vec<Vec<PathBuf>> = vec![
            Vec::new(),
            vec![
                dir.join("Mein riesiges Königreich mit Bergen, Flüssen und einer Küste im Norden.massif"),
                PathBuf::from(r"C:\Users\Jürgen Müller\Documents\Minecraft Karten\Überlebensinsel Version 2 (final).massif"),
                PathBuf::from(r"\\NAS\maps\server spawn.world"),
                dir.join("a folder.massif"),
                dir.join("not there.massif"),
                PathBuf::from("x.massif"),
                PathBuf::from(format!("{}.massif", "Ä".repeat(300))),
            ],
        ];
        let (done, finished) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            crate::i18n::set_language(crate::i18n::Language::German);
            for recent in lists {
                for (size, ppp) in [(vec2(960.0, 640.0), 1.5), (vec2(1280.0, 720.0), 1.25), (vec2(1366.0, 768.0), 1.0), (vec2(1920.0, 1080.0), 1.0)] {
                    let mut home = Home::new(massif_core::Registry::vanilla());
                    home.in_frame = false;
                    let recent = recent.clone();
                    let mut h = egui_kittest::Harness::builder()
                        .with_size(size)
                        .with_pixels_per_point(ppp)
                        .with_accessibility_check(false)
                        .build_ui_state(move |ui, home: &mut Home| {
                            crate::theme::install(ui.ctx());
                            home.ui(ui, &recent, None);
                        }, home);
                    h.run_steps(3);
                }
            }
            let _ = done.send(());
        });
        let drawn = finished.recv_timeout(std::time::Duration::from_secs(60));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(drawn.is_ok(), "a frame of the home screen did not end");
    }

    /// The home screen's first frame waits on no work of rayon's global
    /// pool, which slow loads may hold: see the notes above `BusyPool`; the
    /// ages of the recent maps come later too.
    #[test]
    fn the_first_frame_waits_on_nothing() {
        let mut home = Home::new(massif_core::Registry::vanilla());
        home.in_frame = false;
        let recent = vec![std::env::temp_dir().join("massif-no-such-map.massif")];
        let mut h = egui_kittest::Harness::builder()
            .with_size(vec2(1280.0, 800.0))
            .with_accessibility_check(false)
            .build_ui_state(move |ui, (shown, home): &mut (bool, Home)| {
                // The app's fonts first, as the app has them when it starts.
                if !*shown {
                    crate::theme::install(ui.ctx());
                    crate::theme::set_typeface(ui.ctx(), Default::default());
                    return;
                }
                home.ui(ui, &recent, None);
            }, (false, home));
        h.step();
        h.state_mut().0 = true;
        let busy = BusyPool::hold(std::time::Duration::from_secs(20));
        let start = std::time::Instant::now();
        h.step();
        let first = start.elapsed();
        drop(busy);
        assert!(first < std::time::Duration::from_secs(3), "the first frame took {first:?} while the pool was busy");
        // What was left to the threads comes.
        let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
        loop {
            h.step();
            let home = &h.state().1;
            let done = (home.river.is_some() || home.pond.is_some()) && home.ages.len() == 1;
            if done {
                assert_eq!(home.ages.values().next(), Some(&None), "the map is missing");
                break;
            }
            assert!(std::time::Instant::now() < until, "the picture and the ages never came");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    /// What loads in the pool kept for loads leaves rayon's global pool to
    /// the interface.
    #[test]
    fn loads_leave_the_global_pool_free() {
        use rayon::prelude::*;
        let free = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let held = free.clone();
        let load = std::thread::spawn(move || {
            crate::jobs::in_loading_pool(|| {
                (0..64).into_par_iter().for_each(|_| {
                    let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
                    while !held.load(std::sync::atomic::Ordering::SeqCst) && std::time::Instant::now() < until {
                        std::thread::sleep(std::time::Duration::from_millis(5));
                    }
                })
            })
        });
        std::thread::sleep(std::time::Duration::from_millis(50));
        let start = std::time::Instant::now();
        let sum: u64 = (0..10_000u64).into_par_iter().sum();
        assert_eq!(sum, 49_995_000);
        assert!(start.elapsed() < std::time::Duration::from_secs(3), "the global pool waited {:?}", start.elapsed());
        free.store(true, std::sync::atomic::Ordering::SeqCst);
        load.join().unwrap();
    }

    /// The size of a new map typed a key at a time: what shows is what was
    /// typed, and the map keeps its size, until it is done (Enter); then it
    /// is whole tiles, the nearest. Enter only ends the typing: the map is
    /// not made. Renders the field and its note with MASSIF_SNAPSHOT_DIR.
    #[test]
    fn typing_a_size_waits_for_enter() {
        use egui_kittest::kittest::Queryable;
        use egui::accesskit::Role;
        let mut home = Home::new(massif_core::Registry::vanilla());
        home.in_frame = false;
        // The preview of the new map is drawn on a thread that asks for a
        // frame when done: on a busy machine that comes a few frames late.
        let mut h = egui_kittest::Harness::builder()
            .with_size(vec2(1280.0, 800.0))
            .with_pixels_per_point(std::env::var("MASSIF_SNAPSHOT_PPP").ok().and_then(|s| s.parse().ok()).unwrap_or(1.0))
            .with_accessibility_check(false)
            .with_max_steps(32)
            .wgpu()
            .build_ui_state(move |ui, (made, shown, home): &mut (bool, bool, Home)| {
                // The app's fonts first, as the app has them when it starts.
                if !*shown {
                    crate::theme::install(ui.ctx());
                    crate::theme::set_typeface(ui.ctx(), Default::default());
                    *shown = true;
                    return;
                }
                *made |= home.ui(ui, &[], None).is_some();
            }, (false, false, home));
        h.run();
        let snapshots = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(std::path::PathBuf::from);
        for (typed, expected) in [("1024", 1024), ("1000", 1024), ("5000", 4992)] {
            let width = h.get_all_by_role(Role::SpinButton).next().expect("the width").rect();
            h.get_all_by_role(Role::SpinButton).next().unwrap().click();
            h.run();
            let before = h.state().2.new_map.width;
            let field = |h: &egui_kittest::Harness<'_, (bool, bool, Home)>| h.get_all_by_role(Role::TextInput).find(|n| n.rect().intersects(width)).map(|n| n.value().unwrap_or_default()).expect("the width typed in");
            h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
            h.run();
            for k in 1..=typed.len() {
                h.get_all_by_role(Role::TextInput).find(|n| n.rect().intersects(width)).unwrap().type_text(&typed[k - 1..k]);
                h.run();
                assert_eq!(field(&h), typed[..k], "the field shows what was typed");
                assert_eq!(h.state().2.new_map.width, before, "the size waits while {} is typed", &typed[..k]);
            }
            h.key_press(egui::Key::Enter);
            h.run();
            assert_eq!(h.state().2.new_map.width, expected, "{typed} became whole tiles");
            assert!(!h.state().0, "Enter ended the typing, and did not make the map");
            assert!(h.query_all_by_role(Role::TextInput).all(|n| !n.rect().intersects(width)), "no longer typed in");
            if let Some(dir) = &snapshots
                && typed == "5000"
            {
                std::fs::create_dir_all(dir).unwrap();
                h.render().unwrap().save(dir.join("new-map-size-snapped.png")).unwrap();
            }
        }
    }
}

#[cfg(test)]
mod size_tests {
    use super::*;

    /// No word under a map within the old limit; past it, the memory it
    /// takes (12 KB a tile), plainly too much for a computer that cannot
    /// spare it.
    #[test]
    fn a_larger_map_says_what_it_takes() {
        assert_eq!(size_warning(65_536, 65_536, Some(8 << 30)), None);
        let (text, too_much) = size_warning(131_072, 131_072, Some(64 << 30)).unwrap();
        assert!(!too_much && text.contains("11.7 GiB"), "{text}");
        let (text, too_much) = size_warning(131_072, 65_536, Some(8 << 30)).unwrap();
        assert!(too_much && text.contains("5.9 GiB") && text.contains("8.0 GiB"), "{text}");
        assert!(size_warning(262_144, 262_144, None).is_some_and(|(_, too_much)| !too_much), "unknown memory: no alarm");
        assert_eq!(whole_tiles(300_000), *LARGE_MAP_SIDES.end());
        assert_eq!(thousands(262_144), "262,144");
        assert_eq!(thousands(-1_000), "-1,000");
        assert_eq!(thousands(512), "512");
    }
}

#[cfg(test)]
mod prompt_tests {
    use super::*;
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;

    type State = (Option<HomeAction>, bool, egui::Theme, Home);

    /// The home screen in a window `size` wide and tall, its fonts as the
    /// app has them, what it asked for kept.
    fn harness(size: egui::Vec2, theme: egui::Theme, ppp: f32) -> egui_kittest::Harness<'static, State> {
        let mut home = Home::new(massif_core::Registry::vanilla());
        home.in_frame = false;
        home.wave_time = Some(0.0);
        let mut h = egui_kittest::Harness::builder()
            .with_size(size)
            .with_pixels_per_point(ppp)
            .with_accessibility_check(false)
            .with_max_steps(32)
            .wgpu()
            .build_ui_state(move |ui, (asked, shown, theme, home): &mut State| {
                if !*shown {
                    crate::theme::install(ui.ctx());
                    crate::theme::set_typeface(ui.ctx(), Default::default());
                    *shown = true;
                }
                ui.ctx().set_theme(*theme);
                if let Some(a) = home.ui(ui, &[], None) {
                    *asked = Some(a);
                }
            }, (None, false, theme, home));
        h.run();
        h
    }

    /// The settings a new map was made with before the sentence (Massif
    /// 1.5.0's New map, untouched): its defaults as GenParams has them, the
    /// map's name, size and seed.
    fn made_before(nm: &NewMap) -> GenParams {
        GenParams { name: "New World".into(), seed: parse_seed(&nm.seed), tiles_x: 8, tiles_z: 8, ..GenParams::default() }
    }

    /// Enter on the sentence as it first shows makes the map New map made
    /// before for the same values: no template, the same settings.
    #[test]
    fn the_defaults_make_the_map_as_before() {
        let mut h = harness(vec2(1280.0, 800.0), egui::Theme::Dark, 1.0);
        h.key_press(egui::Key::Enter);
        h.run();
        let expected = made_before(&h.state().3.new_map);
        match h.state().0.clone() {
            Some(HomeAction::Create(p, template)) => {
                assert_eq!(p, expected);
                assert_eq!(template, None);
            }
            other => panic!("Enter made {other:?}"),
        }
    }

    /// The words written over the background read on it: over the pond and
    /// the river, by day and by night, the words' ink and the small words'
    /// weaker one stand 4.5 times apart from the picture's worst cells (the
    /// lightest under light words, the darkest under dark ones, a few
    /// sparkles left out) under the veil as it is at the highest of the
    /// small words, the line under the sentence.
    #[test]
    fn the_small_words_read_over_the_background() {
        use crate::backdrop::{Background, Style, luminance, rgb_f};
        let page = Color32::from_rgb(248, 248, 249);
        let (cols, rows) = (1400 / 6, 1000 / 6);
        let mut failed = Vec::new();
        for style in [Style::Pond, Style::River, Style::Axolotl] {
            for dark in [false, true] {
                let pal = Palette::themed(dark, false);
                let background = Background { style, ..Background::default() };
                let ink = Ink::over(&background, &pal);
                // Where the line under the sentence is, in a window of the
                // usual size.
                let mut h = harness(vec2(1280.0, 800.0), if dark { egui::Theme::Dark } else { egui::Theme::Light }, 1.0);
                h.state_mut().3.background = background;
                h.run();
                let y = h.get_by_label("Sea level").rect().top() as f32;
                let cover = veil_alpha(h.state().3.art, y, &ink);
                let mut cells = Vec::new();
                for t in [0.0, 7.3, 13.1] {
                    let frame = match style {
                        Style::River => crate::river::River::default().frame(&pal, page, cols, rows, t),
                        Style::Axolotl => crate::axolotl::Pool::default().frame(&pal, page, cols, rows, t),
                        _ => crate::pond::Pond::default().frame(&pal, page, cols, rows, t),
                    };
                    // The axolotl floats above the words: only the rows
                    // under it, where the words are, count.
                    let from = if style == Style::Axolotl { rows * 62 / 100 * cols } else { 0 };
                    cells.extend(frame.pixels[from..].iter().map(|&c| rgb_f(c)));
                }
                cells.sort_by(|a, b| luminance(*a).total_cmp(&luminance(*b)));
                let veil = rgb_f(ink.veil);
                for (name, c) in [("text", ink.text), ("weak", ink.weak)] {
                    let l = luminance(rgb_f(c));
                    let light = l > 0.5;
                    let worst = if light { cells[cells.len() * 99 / 100] } else { cells[cells.len() / 100] };
                    let seen = luminance([0, 1, 2].map(|k| worst[k] + (veil[k] - worst[k]) * cover));
                    let ratio = (l.max(seen) + 0.05) / (l.min(seen) + 0.05);
                    if std::env::var_os("MASSIF_PERF").is_some() {
                        eprintln!("{style:?} {} {name}: veil {cover:.2} there, {ratio:.2}", if dark { "dark" } else { "light" });
                    }
                    if ratio < 4.5 {
                        failed.push(format!("{style:?} {} {name}: {ratio:.2}", if dark { "dark" } else { "light" }));
                    }
                }
            }
        }
        assert!(failed.is_empty(), "{failed:?}");
    }

    /// The words change the map: a height, a land, a sea; Surprise me picks
    /// the same land for the same seed.
    #[test]
    fn the_sentence_sets_the_map() {
        let mut h = harness(vec2(1280.0, 800.0), egui::Theme::Light, 1.0);
        h.get(egui_kittest::kittest::by().role(Role::ComboBox).value("Hills")).click();
        h.run();
        h.get_by_label("Mountains").click();
        h.run();
        h.get(egui_kittest::kittest::by().role(Role::ComboBox).value("384")).click();
        h.run();
        h.get_by_label("2,048 blocks").click();
        h.run();
        h.get_by_label("Sea level").click();
        h.run();
        let nm = &h.state().3.new_map;
        assert!(nm.sea);
        let p = nm.params();
        assert_eq!((p.landform, p.min_y, p.max_y, p.sea_level), (Landform::Mountains, -64, 1984, 63));
        // The sea's field types a level in.
        let sea = h.get_all_by_role(Role::SpinButton).last().expect("the sea level").rect();
        h.get_all_by_role(Role::SpinButton).last().unwrap().click();
        h.run();
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.get_all_by_role(Role::TextInput).find(|n| n.rect().intersects(sea)).unwrap().type_text("40");
        h.key_press(egui::Key::Enter);
        h.run();
        assert_eq!(h.state().3.new_map.params().sea_level, 40);
        assert!(h.state().0.is_none(), "Enter ended the typing only");
        // Taken off again: the land's own level.
        h.get_by_label("Sea level").click();
        h.run();
        assert_eq!(h.state().3.new_map.params().sea_level, 63);

        let mut nm = NewMap::new(massif_core::Registry::vanilla());
        nm.surprise = true;
        let mut lands = std::collections::HashSet::new();
        for seed in 0..40 {
            nm.seed = seed.to_string();
            let (a, b) = (nm.made(), nm.made());
            assert_eq!(a, b, "the same seed, the same land");
            lands.insert(format!("{:?} {:?}", a.0.landform, a.1));
        }
        assert!(lands.len() > 4, "the seeds pick lands of all sorts: {lands:?}");
    }

    /// Frames of the home screen for a video of the backgrounds' motion,
    /// with MASSIF_VIDEO_DIR: six seconds at 30 a second of the river by
    /// day and at dusk and of the pond by day, numbered PNGs in a folder
    /// each (ffmpeg makes them a video).
    #[test]
    #[ignore]
    fn motion_frames() {
        use crate::backdrop::{Background, Style};
        let Some(dir) = std::env::var_os("MASSIF_VIDEO_DIR").map(PathBuf::from) else { return };
        for (name, style, theme) in [("river-light", Style::River, egui::Theme::Light), ("river-dark", Style::River, egui::Theme::Dark), ("pond-light", Style::Pond, egui::Theme::Light)] {
            let out = dir.join(name);
            std::fs::create_dir_all(&out).unwrap();
            let mut h = harness(vec2(1280.0, 800.0), theme, 1.0);
            h.state_mut().3.background = Background { style, ..Background::default() };
            for f in 0..180 {
                h.state_mut().3.wave_time = Some(f as f64 / 30.0);
                h.run();
                h.render().unwrap().save(out.join(format!("{f:04}.png"))).unwrap();
            }
        }
    }

    /// The sentence's chunks: a field with its comma, never apart; a
    /// clause after a field sticks to it.
    #[test]
    fn a_sentence_breaks_between_words() {
        let chunks = sentence("A {size} map, {height} high from {bottom}, with {terrain}");
        assert_eq!(chunks[1], vec![Bit::Slot(Slot::Size)]);
        assert_eq!(chunks[6], vec![Bit::Slot(Slot::Bottom), Bit::Word(",".into())]);
        let mut more = chunks.clone();
        more.extend(sentence(", made of {blocks}"));
        glue_leading_punctuation(&mut more);
        assert_eq!(more.len(), chunks.len() + 3);
        assert_eq!(more[chunks.len() - 1], vec![Bit::Slot(Slot::Terrain), Bit::Word(",".into())]);
        assert_eq!(height_choices(-64), vec![384, 512, 1024, 2048, 2096]);
        assert_eq!(height_choices(-2032), vec![2352, 4064]);
    }

    /// Renders of the home screen with MASSIF_SNAPSHOT_DIR: light and dark,
    /// a select open, a sea level, a narrow window where the sentence wraps
    /// (MASSIF_SNAPSHOT_PPP=2 as on a Retina screen).
    #[test]
    fn the_sentence_renders() {
        let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from) else { return };
        std::fs::create_dir_all(&dir).unwrap();
        let ppp: f32 = std::env::var("MASSIF_SNAPSHOT_PPP").ok().and_then(|s| s.parse().ok()).unwrap_or(1.0);
        let suffix = if ppp > 1.0 { "@2x" } else { "" };
        for (theme, name) in [(egui::Theme::Light, "light"), (egui::Theme::Dark, "dark")] {
            let mut h = harness(vec2(1280.0, 800.0), theme, ppp);
            h.render().unwrap().save(dir.join(format!("home-prompt-{name}{suffix}.png"))).unwrap();
            h.get(egui_kittest::kittest::by().role(Role::ComboBox).value("Hills")).click();
            h.run();
            h.render().unwrap().save(dir.join(format!("home-prompt-{name}-land-open{suffix}.png"))).unwrap();
            h.key_press(egui::Key::Escape);
            h.run();
            h.get_by_label("Sea level").click();
            h.run();
            h.render().unwrap().save(dir.join(format!("home-prompt-{name}-sea{suffix}.png"))).unwrap();
            let mut h = harness(vec2(900.0, 700.0), theme, ppp);
            h.get_by_label("Sea level").click();
            h.run();
            h.render().unwrap().save(dir.join(format!("home-prompt-{name}-narrow{suffix}.png"))).unwrap();
        }
    }
}
