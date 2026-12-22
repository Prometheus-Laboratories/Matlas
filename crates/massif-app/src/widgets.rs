//! Controls of our own, where egui's look like a toolkit's.
//!
//! [`Field`] is a number as current interfaces show one: a slim track
//! filled up to its value with a thumb on it, and the value beside it —
//! pressed anywhere on the track, the thumb goes there (Shift: finely);
//! the value is dragged sideways, or clicked and typed in. [`checkbox`],
//! [`well`] and [`row`] draw the rest of a group of settings.

use crate::theme::{self, Icon, Palette, RichTextExt};
use egui::emath::Numeric;
use egui::{Align2, Color32, CornerRadius, CursorIcon, FontId, Rect, Response, Sense, SliderClamping, Stroke, StrokeKind, TextEdit, Ui, UiBuilder, Vec2, Widget, pos2, vec2};
use std::ops::RangeInclusive;

type Formatter<'a> = Box<dyn 'a + Fn(f64, RangeInclusive<usize>) -> String>;
type Parser<'a> = Box<dyn 'a + Fn(&str) -> Option<f64>>;

/// A number shown as a slim slider with its value, to slide or to type.
pub struct Field<'a> {
    get_set: Box<dyn 'a + FnMut(Option<f64>) -> f64>,
    range: RangeInclusive<f64>,
    integer: bool,
    suffix: String,
    text: Option<String>,
    max_decimals: Option<usize>,
    logarithmic: bool,
    width: Option<f32>,
    clamping: SliderClamping,
    formatter: Option<Formatter<'a>>,
    parser: Option<Parser<'a>>,
}

impl<'a> Field<'a> {
    pub fn new<N: Numeric>(value: &'a mut N, range: RangeInclusive<N>) -> Self {
        Self {
            get_set: Box::new(move |v: Option<f64>| {
                if let Some(v) = v {
                    *value = N::from_f64(v);
                }
                value.to_f64()
            }),
            range: range.start().to_f64()..=range.end().to_f64(),
            integer: N::INTEGRAL,
            suffix: String::new(),
            text: None,
            max_decimals: None,
            logarithmic: false,
            width: None,
            clamping: SliderClamping::Always,
            formatter: None,
            parser: None,
        }
    }


    /// Written after the value: units.
    pub fn suffix(mut self, suffix: impl ToString) -> Self {
        self.suffix = suffix.to_string();
        self
    }

    /// A name written in the bar, the value after it.
    pub fn text(mut self, text: impl ToString) -> Self {
        self.text = Some(text.to_string());
        self
    }

    pub fn max_decimals(mut self, n: usize) -> Self {
        self.max_decimals = Some(n);
        self
    }

    /// Spread the range evenly in ratios rather than in steps.
    pub fn logarithmic(mut self, on: bool) -> Self {
        self.logarithmic = on;
        self
    }

    /// How wide it is, rather than what the row leaves it.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Whether a value typed in may lie past the range (dragging stays in it).
    pub fn clamping(mut self, clamping: SliderClamping) -> Self {
        self.clamping = clamping;
        self
    }

    pub fn custom_formatter(mut self, f: impl 'a + Fn(f64, RangeInclusive<usize>) -> String) -> Self {
        self.formatter = Some(Box::new(f));
        self
    }

    pub fn custom_parser(mut self, f: impl 'a + Fn(&str) -> Option<f64>) -> Self {
        self.parser = Some(Box::new(f));
        self
    }

    fn get(&mut self) -> f64 {
        (self.get_set)(None)
    }

    fn set(&mut self, v: f64) {
        (self.get_set)(Some(if self.integer { v.round() } else { v }));
    }

    /// Where `v` lies along the bar, 0 to 1.
    fn fraction(&self, v: f64) -> f64 {
        let (a, b) = (*self.range.start(), *self.range.end());
        if b <= a {
            return 0.0;
        }
        let t = if self.logarithmic && a > 0.0 { (v / a).ln() / (b / a).ln() } else { (v - a) / (b - a) };
        t.clamp(0.0, 1.0)
    }

    /// The value at `t` along the bar.
    fn at(&self, t: f64) -> f64 {
        let (a, b) = (*self.range.start(), *self.range.end());
        let t = t.clamp(0.0, 1.0);
        if self.logarithmic && a > 0.0 { a * (b / a).powf(t) } else { a + (b - a) * t }
    }

    fn format(&self, v: f64) -> String {
        if let Some(f) = &self.formatter {
            let d = self.max_decimals.unwrap_or(3);
            return f(v, 0..=d);
        }
        let decimals = if self.integer {
            0
        } else {
            let auto = if v.abs() >= 100.0 { 0 } else if v.abs() >= 10.0 { 1 } else { 2 };
            self.max_decimals.map_or(auto, |m| m.min(auto.max(m.min(2))))
        };
        let mut s = format!("{v:.decimals$}");
        if s.contains('.') {
            s = s.trim_end_matches('0').trim_end_matches('.').to_owned();
        }
        if s == "-0" {
            s = "0".into();
        }
        format!("{s}{}", self.suffix)
    }

    fn parse(&self, s: &str) -> Option<f64> {
        if let Some(p) = &self.parser {
            return p(s);
        }
        let s = s.trim();
        let s = if self.suffix.trim().is_empty() { s } else { s.trim_end_matches(self.suffix.trim()).trim() };
        parse_number(s, self.integer)
    }
}

/// A seed: a number typed in (no track: a seed is not a quantity to
/// slide), after a dice that draws another. Whether it changed.
pub fn seed<N: Numeric>(ui: &mut Ui, value: &mut N, most: N, width: f32) -> bool {
    let mut v = value.to_f64().max(0.0) as i64;
    // Values saved larger than the range stay as they are until typed.
    let top = (most.to_f64() as i64).max(v);
    let id = format!("seed {:?}", ui.next_auto_id());
    let (mut changed, clicked) = input_group_wide(ui, &id, &mut [Part::Whole(&mut v, 0..=top, 1.0), Part::Button(Icon::Dices, tr!("Another seed"))], Some(width));
    if clicked == Some(1) {
        v = next_seed(v as f64, most.to_f64()) as i64;
        changed = true;
    }
    if changed {
        *value = N::from_f64(v as f64);
    }
    changed
}

/// The seed the dice draws after `v`, 0 to `most`.
pub fn next_seed(v: f64, most: f64) -> f64 {
    let (v, m) = (v.max(0.0) as u64, most.max(0.0) as u64 + 1);
    (v.wrapping_mul(2_654_435_761).wrapping_add(97) % m) as f64
}

/// Colours in a row of small squares from `at` (their left middle), each
/// outlined by a hairline, as a SatMap palette's swatches. Their right edge.
pub fn swatch_row(painter: &egui::Painter, pal: &Palette, colors: &[Color32], at: egui::Pos2) -> f32 {
    const SIDE: f32 = 9.0;
    const GAP: f32 = 2.0;
    let mut x = at.x;
    for c in colors {
        let r = Rect::from_min_size(pos2(x, at.y - SIDE / 2.0), vec2(SIDE, SIDE));
        painter.rect(r, 2, *c, Stroke::new(0.5, pal.border), StrokeKind::Inside);
        x += SIDE + GAP;
    }
    x - GAP
}

/// A number as people type one: `12.5`, `12,5` (a comma for the decimal
/// point), `1 024` or, in a whole number, `1,024`; or a little sum,
/// `2*64`, `(10 + 6) / 4`, `-3`. `None` when it is none of these.
pub fn parse_number(s: &str, whole: bool) -> Option<f64> {
    let s: String = s.chars().filter(|c| !c.is_whitespace() && !matches!(c, '_' | '\'' | '\u{202f}' | '\u{a0}')).collect();
    if s.is_empty() {
        return None;
    }
    // Commas: thousands in a whole number written so (1,024 or 65,536),
    // else the decimal point.
    let thousands = whole && !s.contains('.') && s.split(',').skip(1).all(|g| g.len() == 3 && g.bytes().all(|b| b.is_ascii_digit())) && s.contains(',');
    let s = if thousands { s.replace(',', "") } else { s.replace(',', ".") };
    let s = s.replace(['×', '·'], "*").replace(['÷', ':'], "/").replace('−', "-");
    if let Ok(v) = s.parse::<f64>() {
        return v.is_finite().then_some(v);
    }
    let mut sum = Sum { s: s.as_bytes(), at: 0 };
    let v = sum.add()?;
    (sum.at == s.len() && v.is_finite()).then_some(v)
}

/// A percentage typed (`45`, `45 %`, `12,5%`) as a fraction (0.45).
pub fn parse_percent(s: &str) -> Option<f64> {
    parse_number(s.trim().trim_end_matches('%'), false).map(|v| v / 100.0)
}

/// A little sum read left to right: + − × ÷ and brackets.
struct Sum<'a> {
    s: &'a [u8],
    at: usize,
}

impl Sum<'_> {
    fn peek(&self) -> Option<u8> {
        self.s.get(self.at).copied()
    }

    fn add(&mut self) -> Option<f64> {
        let mut v = self.mul()?;
        while let Some(op @ (b'+' | b'-')) = self.peek() {
            self.at += 1;
            let w = self.mul()?;
            v = if op == b'+' { v + w } else { v - w };
        }
        Some(v)
    }

    fn mul(&mut self) -> Option<f64> {
        let mut v = self.atom()?;
        while let Some(op @ (b'*' | b'/')) = self.peek() {
            self.at += 1;
            let w = self.atom()?;
            v = if op == b'*' { v * w } else { v / w };
        }
        Some(v)
    }

    fn atom(&mut self) -> Option<f64> {
        match self.peek()? {
            b'-' => {
                self.at += 1;
                Some(-self.atom()?)
            }
            b'+' => {
                self.at += 1;
                self.atom()
            }
            b'(' => {
                self.at += 1;
                let v = self.add()?;
                (self.peek() == Some(b')')).then(|| self.at += 1)?;
                Some(v)
            }
            _ => {
                let start = self.at;
                while self.peek().is_some_and(|b| b.is_ascii_digit() || b == b'.' || b == b'e' || b == b'E') {
                    self.at += 1;
                }
                std::str::from_utf8(&self.s[start..self.at]).ok()?.parse().ok()
            }
        }
    }
}

/// The number of a formatted value, and its unit: `133 blocks` → `133`,
/// ` blocks`.
fn split_unit(s: &str) -> (&str, &str) {
    match s.char_indices().rev().find(|(_, c)| c.is_ascii_digit()) {
        Some((i, c)) => s.split_at(i + c.len_utf8()),
        None => (s, ""),
    }
}

/// The radius of a slider's thumb.
const THUMB: f32 = 6.0;
/// The least width of a field's value, room enough to type a number in.
const VALUE_MIN: f32 = 38.0;
/// Between the end of a track (its thumb's edge) and the value.
const GAP: f32 = 14.0;
/// How much wider than its value the box a value is typed in is, to its
/// left: still GAP − EDIT_PAD clear of the thumb.
const EDIT_PAD: f32 = 6.0;

/// All the text of the text field `id` chosen.
fn select_all(ui: &Ui, id: egui::Id, text: &str) {
    if let Some(mut state) = TextEdit::load_state(ui.ctx(), id) {
        state.cursor.set_char_range(Some(egui::text::CCursorRange::select_all_str(text)));
        state.store(ui.ctx(), id);
        ui.ctx().request_repaint();
    }
}

impl Widget for Field<'_> {
    fn ui(mut self, ui: &mut Ui) -> Response {
        let pal = Palette::of(ui);
        let height = ui.spacing().interact_size.y.clamp(20.0, 26.0);
        let width = self.width.unwrap_or_else(|| ui.available_width().min(ui.spacing().slider_width + 70.0)).max(44.0);
        let (rect, mut response) = ui.allocate_exact_size(vec2(width, height), Sense::click_and_drag());
        let id = response.id;
        let value = self.get();
        let font = FontId::proportional(12.0);

        let Geometry { named, inner, value: value_rect, edit: edit_rect, x0, x1, has_track } = self.layout(ui, rect, value);
        let on_value = |p: egui::Pos2| !has_track || p.x >= value_rect.left() - 6.0;

        // ---- typed in --------------------------------------------------------
        let editing: Option<String> = ui.data(|d| d.get_temp(id));
        if let Some(mut buffer) = editing {
            if has_track {
                self.paint_track(ui, &pal, rect, named, inner, x0, x1, value, false, false);
            }
            let edit = ui.put(
                edit_rect,
                TextEdit::singleline(&mut buffer)
                    .font(FontId::proportional(12.0))
                    .align(Align2::CENTER_CENTER)
                    .margin(vec2(6.0, 2.0)),
            );
            let first = ui.data(|d| d.get_temp::<bool>(id.with("focus")).is_none());
            if first {
                edit.request_focus();
                ui.data_mut(|d| d.insert_temp(id.with("focus"), true));
                // The caret where the number was clicked, as in any text:
                // a digit typed goes there, nothing is replaced.
                let at: Option<egui::Pos2> = ui.data(|d| d.get_temp(id.with("click")));
                // Measured against the number as it was drawn when clicked.
                let galley = ui.painter().layout_no_wrap(buffer.clone(), FontId::proportional(12.0), pal.text);
                let drawn: Option<f32> = ui.data(|d| d.get_temp(id.with("number at")));
                let left = drawn.unwrap_or(edit_rect.center().x - galley.size().x / 2.0);
                // Come to without a click: all of it chosen, so that what is
                // typed replaces it.
                let range = match at {
                    Some(p) => egui::text::CCursorRange::one(galley.cursor_from_pos(vec2(p.x - left, galley.size().y / 2.0))),
                    None => egui::text::CCursorRange::two(galley.begin(), galley.end()),
                };
                let mut state = TextEdit::load_state(ui.ctx(), edit.id).unwrap_or_default();
                state.cursor.set_char_range(Some(range));
                state.store(ui.ctx(), edit.id);
            } else if edit.double_clicked() {
                // A double-click takes the whole number, not a word of it
                // (`2` of `2.36`).
                select_all(ui, edit.id, &buffer);
            }
            let (enter, escape) = ui.input(|i| (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
            if edit.lost_focus() || enter || escape {
                // The key ends the typing and does nothing else (Escape does
                // not also close the panel, Enter not also apply).
                ui.input_mut(|i| {
                    i.consume_key(egui::Modifiers::NONE, egui::Key::Enter);
                    i.consume_key(egui::Modifiers::NONE, egui::Key::Escape);
                });
                ui.data_mut(|d| {
                    d.remove::<String>(id);
                    d.remove::<bool>(id.with("focus"));
                    d.remove::<egui::Pos2>(id.with("click"));
                });
                if !escape && let Some(v) = self.parse(&buffer) {
                    let v = match self.clamping {
                        SliderClamping::Never => v,
                        _ => v.clamp(*self.range.start(), *self.range.end()),
                    };
                    if v != value {
                        self.set(v);
                        response.mark_changed();
                    }
                }
            } else {
                ui.data_mut(|d| d.insert_temp(id, buffer));
            }
            return response;
        }

        // ---- the mouse ---------------------------------------------------------
        // On the track: the thumb goes where the pointer is, at once (Shift:
        // finely, from where it is). On the value: dragged sideways it
        // changes; clicked, it is typed in.
        let (origin, pointer, fine, primary) = ui.input(|i| (i.pointer.press_origin(), i.pointer.interact_pos(), i.modifiers.shift, i.pointer.primary_down()));
        let grabbed = response.is_pointer_button_down_on() && primary;
        let from_value = origin.is_some_and(on_value);
        let mut sliding = false;
        if grabbed && !from_value && let Some(p) = pointer {
            sliding = true;
            let last: f64 = ui.data(|d| d.get_temp(id.with("drag"))).unwrap_or_else(|| self.fraction(value));
            let span = (x1 - x0).max(1.0) as f64;
            let t = if fine { last + ui.input(|i| i.pointer.delta().x) as f64 * 0.1 / span } else { (p.x - x0) as f64 / span }.clamp(0.0, 1.0);
            ui.data_mut(|d| d.insert_temp(id.with("drag"), t));
            let v = self.at(t);
            if v != value {
                self.set(v);
                response.mark_changed();
            }
        } else if response.dragged() && from_value && primary {
            let dx = response.drag_delta().x as f64 * if fine { 0.1 } else { 1.0 };
            let start: f64 = if response.drag_started() { self.fraction(value) } else { ui.data(|d| d.get_temp(id.with("drag"))).unwrap_or_else(|| self.fraction(value)) };
            let t = (start + dx / 180.0).clamp(0.0, 1.0);
            ui.data_mut(|d| d.insert_temp(id.with("drag"), t));
            let v = self.at(t);
            if v != value {
                self.set(v);
                response.mark_changed();
            }
        } else if response.clicked()
            && let Some(at) = response.interact_pointer_pos().filter(|p| on_value(*p))
        {
            let shown = self.format(value);
            let plain = shown.trim_end_matches(self.suffix.as_str()).trim().to_owned();
            ui.data_mut(|d| {
                d.insert_temp(id, plain);
                d.insert_temp(id.with("click"), at);
            });
            ui.ctx().request_repaint();
        }
        if !grabbed && !response.dragged() {
            ui.data_mut(|d| d.remove::<f64>(id.with("drag")));
        }
        let over_value = response.hover_pos().is_some_and(on_value);
        if (response.hovered() && over_value) || (response.dragged() && from_value) {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        }
        response.widget_info(|| egui::WidgetInfo::slider(ui.is_enabled(), value, self.text.as_deref().unwrap_or("")));

        // ---- drawing -----------------------------------------------------------
        if ui.is_rect_visible(rect) {
            let value = self.get();
            let painter = ui.painter();
            let hot_value = over_value && response.hovered() || response.dragged() && from_value;
            if has_track {
                self.paint_track(ui, &pal, rect, named, inner, x0, x1, value, response.hovered() && !over_value, sliding);
                if hot_value {
                    painter.rect_filled(value_rect.expand2(vec2(5.0, -3.0)), theme::nested(theme::control_radius(ui), 3.0), theme::mix(pal.panel, pal.text, 0.09));
                }
            } else {
                let lit = response.hovered() || response.dragged();
                let fill = if lit { theme::mix(pal.control(), pal.text, 0.07) } else { pal.control() };
                painter.rect(rect, theme::control_radius(ui), fill, Stroke::new(1.0, pal.control_border()), StrokeKind::Inside);
                if let Some(name) = &self.text {
                    painter.text(inner.left_center(), Align2::LEFT_CENTER, name, font.clone(), pal.weak);
                }
            }
            // The number, and its unit after it, dimmer.
            let shown = self.format(value);
            let (number, unit) = split_unit(&shown);
            let unit = painter.layout_no_wrap(unit.to_owned(), font.clone(), pal.weak);
            let number = painter.layout_no_wrap(number.to_owned(), font, pal.text);
            let total = number.size().x + unit.size().x;
            // Against the right edge where the field is laid from the right
            // (the rows of a well) or holds its name; else just after the
            // track, where values line up under one another.
            let from_right = named || ui.layout().main_dir() == egui::Direction::RightToLeft;
            let left = if !has_track && !named {
                rect.center().x - total / 2.0
            } else if from_right || !has_track {
                value_rect.right() - total
            } else {
                value_rect.left()
            };
            let y = |g: &egui::Galley| rect.center().y - g.size().y / 2.0;
            painter.galley(pos2(left + number.size().x, y(&unit)), unit.clone(), pal.weak);
            painter.galley(pos2(left, y(&number)), number, pal.text);
            // Where the number starts, for a click that types into it.
            ui.data_mut(|d| d.insert_temp(id.with("number at"), left));
        }
        response
    }
}

/// Where the parts of a [`Field`] lie.
struct Geometry {
    named: bool,
    /// The field less its pill's ends.
    inner: Rect,
    /// The value's column.
    value: Rect,
    /// The box a value is typed in.
    edit: Rect,
    /// The track, from the thumb's middle at the least to at the most.
    x0: f32,
    x1: f32,
    /// Whether there is room for a track (else the value alone).
    has_track: bool,
}

impl Field<'_> {
    /// Lays out `[name] track value` in `rect`. The value is as wide as its
    /// widest, so that the track does not move as it changes. A field too
    /// narrow for a track is its value alone, in a pill, dragged sideways.
    fn layout(&self, ui: &Ui, rect: Rect, value: f64) -> Geometry {
        let font = FontId::proportional(12.0);
        let measure = |s: &str| ui.painter().layout_no_wrap(s.to_owned(), font.clone(), Color32::WHITE).size().x;
        // The widest of values along the whole range (with all their
        // decimals), not only the one shown: the track then stays put while
        // the value is dragged, and fields of a range line up.
        let along = [0.0, 0.123_456, 0.555_555, 0.876_543, 1.0].map(|t| self.format(self.at(t)));
        let past = (!self.range.contains(&value)).then(|| self.format(value));
        let widest = along.iter().chain(past.iter()).map(|s| measure(s)).fold(0.0f32, f32::max);
        let named = self.text.is_some();
        let inner = if named { rect.shrink2(vec2(10.0, 0.0)) } else { rect };
        let name_w = self.text.as_ref().map_or(0.0, |n| measure(n) + 10.0);
        // A field wide enough keeps a column for its value, so that the
        // tracks of a group of them end together.
        let column = if inner.width() - name_w >= 130.0 { 68.0 } else { 0.0 };
        // At least VALUE_MIN, so that the box a value is typed in fits in
        // it, and the track ends GAP short of it: the thumb never touches
        // the value, shown or typed in.
        let value_w = (widest + 2.0).max(column).max(VALUE_MIN).min(inner.width());
        let value_rect = Rect::from_min_max(pos2(inner.right() - value_w, rect.top()), pos2(inner.right(), rect.bottom()));
        let (x0, x1) = (inner.left() + name_w + THUMB + 1.0, value_rect.left() - GAP - THUMB);
        let has_track = x1 - x0 >= 24.0;
        // Over the value's own column (a little wider, as far as the
        // field's end), clear of the track.
        let edit = if has_track { Rect::from_min_max(pos2(value_rect.left() - EDIT_PAD, rect.top() + 1.0), pos2(rect.right(), rect.bottom() - 1.0)) } else { rect };
        Geometry { named, inner, value: value_rect, edit, x0, x1, has_track }
    }

    /// The slim track of a slider, filled up to its value, and its thumb;
    /// in a pill of its own, with its name, for a named field.
    #[allow(clippy::too_many_arguments)]
    fn paint_track(&self, ui: &Ui, pal: &Palette, rect: Rect, named: bool, inner: Rect, x0: f32, x1: f32, value: f64, hovered: bool, sliding: bool) {
        let painter = ui.painter();
        if named {
            painter.rect(rect, theme::control_radius(ui), pal.control(), Stroke::new(1.0, pal.control_border()), StrokeKind::Inside);
            if let Some(name) = &self.text {
                painter.text(inner.left_center(), Align2::LEFT_CENTER, name, FontId::proportional(12.0), pal.weak);
            }
        }
        let cy = rect.center().y;
        let t = self.fraction(value) as f32;
        let x = x0 + (x1 - x0) * t;
        let rail = theme::mix(if named { pal.control() } else { pal.panel }, pal.text, if pal.dark { 0.17 } else { 0.14 });
        let track = Rect::from_min_max(pos2(x0 - THUMB, cy - 2.0), pos2(x1 + THUMB, cy + 2.0));
        painter.rect_filled(track, 2, rail);
        if t > 0.0 {
            painter.rect_filled(Rect::from_min_max(track.min, pos2(x, track.max.y)), 2, pal.accent);
        }
        let c = pos2(x, cy);
        let r = if sliding { THUMB + 1.0 } else { THUMB };
        if hovered || sliding {
            painter.circle_filled(c, r + 4.5, pal.accent.gamma_multiply(if sliding { 0.30 } else { 0.18 }));
        }
        painter.circle_filled(c + vec2(0.0, 1.0), r + 0.5, Color32::from_black_alpha(if pal.dark { 90 } else { 40 }));
        let (fill, edge) = if pal.dark { (Color32::from_rgb(244, 244, 246), Color32::from_black_alpha(60)) } else { (Color32::WHITE, Color32::from_black_alpha(55)) };
        painter.circle(c, r, fill, Stroke::new(1.0, edge));
    }
}

/// A checkbox as current interfaces draw them: a rounded square, filled
/// with the accent and ticked when on.
pub fn checkbox(ui: &mut Ui, on: &mut bool, text: impl Into<egui::WidgetText>) -> Response {
    const BOX: f32 = 16.0;
    let pal = Palette::of(ui);
    let text: egui::WidgetText = text.into();
    let gap = if text.is_empty() { 0.0 } else { 8.0 };
    let galley = (!text.is_empty()).then(|| text.into_galley(ui, None, ui.available_width() - BOX - gap, egui::TextStyle::Button));
    let text_size = galley.as_ref().map_or(egui::Vec2::ZERO, |g| g.size());
    let size = vec2(BOX + gap + text_size.x, text_size.y.max(BOX).max(ui.spacing().interact_size.y.min(22.0)));
    let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
        crate::sounds::play(crate::sounds::Cue::Toggle);
    }
    let label = galley.as_ref().map(|g| g.text().to_owned()).unwrap_or_default();
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), *on, &label));
    if ui.is_rect_visible(rect) {
        let t = ui.ctx().animate_bool_with_time(response.id.with("on"), *on, if theme::reduce_motion(ui.ctx()) { 0.0 } else { 0.1 });
        let square = Rect::from_center_size(pos2(rect.left() + BOX / 2.0, rect.center().y), egui::Vec2::splat(BOX));
        let painter = ui.painter();
        let edge = theme::mix(pal.control_border(), pal.text, if response.hovered() { 0.4 } else { 0.2 });
        painter.rect(square, 5, if pal.dark { pal.well() } else { Color32::WHITE }, Stroke::new(1.2, edge), StrokeKind::Inside);
        if t > 0.0 {
            painter.rect_filled(square, 5, pal.accent.gamma_multiply(t));
            let at = |x: f32, y: f32| square.min + vec2(x, y) * BOX;
            painter.line(vec![at(0.27, 0.52), at(0.44, 0.68), at(0.74, 0.34)], Stroke::new(1.8, pal.on_accent().gamma_multiply(t)));
        }
        if let Some(galley) = galley {
            painter.galley(pos2(square.right() + gap, rect.center().y - galley.size().y / 2.0), galley, ui.visuals().text_color());
        }
    }
    response
}

/// A switch: on or off, its knob sliding over, the accent when on.
pub fn switch(ui: &mut Ui, on: &mut bool) -> Response {
    let pal = Palette::of(ui);
    let (rect, mut response) = ui.allocate_exact_size(vec2(34.0, 20.0), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
        crate::sounds::play(crate::sounds::Cue::Toggle);
    }
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Switch, ui.is_enabled(), *on, ""));
    if ui.is_rect_visible(rect) {
        let t = ui.ctx().animate_bool_with_time(response.id.with("on"), *on, if theme::reduce_motion(ui.ctx()) { 0.0 } else { 0.12 });
        let off = if pal.dark { theme::mix(pal.well(), pal.text, 0.18) } else { theme::mix(Color32::WHITE, pal.text, 0.16) };
        let track = theme::mix(off, pal.accent, t);
        ui.painter().rect_filled(rect, theme::PILL, track);
        let r = rect.height() / 2.0 - 2.5;
        let x = egui::lerp(rect.left() + 2.5 + r..=rect.right() - 2.5 - r, t);
        let knob = pos2(x, rect.center().y);
        ui.painter().circle_filled(knob + vec2(0.0, 0.8), r, Color32::from_black_alpha(50));
        ui.painter().circle_filled(knob, r, Color32::WHITE);
        if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
    }
    response
}

/// How far a piece of work is, as the loaders show that Massif works: two
/// rows of small dots filling from the left in the accent, the few at the
/// edge twinkling, and the share done beside them. With no fraction (the
/// end not known) a wave runs along the dots and no share is written.
/// `width` takes in the share.
pub fn progress(ui: &mut Ui, fraction: Option<f32>, width: f32) -> Response {
    let pal = Palette::of(ui);
    let font = FontId::proportional(11.5);
    // Room for "100%" whatever the share, so that the dots do not shift.
    let label_w = fraction.map_or(0.0, |_| ui.fonts_mut(|f| f.layout_no_wrap("100%".into(), font.clone(), pal.weak).size().x) + 8.0);
    let h = ui.fonts_mut(|f| f.row_height(&font)).max(crate::loader::BAR_H);
    let (rect, response) = ui.allocate_exact_size(vec2(width.max(label_w + 20.0), h), Sense::hover());
    response.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(egui::Role::ProgressIndicator, true, tr!("Progress"));
        info.value = fraction.map(|f| (f.clamp(0.0, 1.0) * 100.0) as f64);
        info
    });
    let bar = Rect::from_min_max(pos2(rect.left(), rect.center().y - crate::loader::BAR_H / 2.0), pos2(rect.right() - label_w, rect.center().y + crate::loader::BAR_H / 2.0));
    // What the work reports, eased and kept moving between its figures.
    let now = ui.input(|i| i.time);
    let shown = fraction.map(|f| {
        let still = theme::reduce_motion(ui.ctx());
        let mut s = ui.ctx().data(|d| d.get_temp::<crate::loader::Smooth>(response.id)).unwrap_or_else(|| crate::loader::Smooth::new(f, now));
        let v = s.show(f, now, still);
        ui.ctx().data_mut(|d| d.insert_temp(response.id, s));
        (v, s.waiting(now))
    });
    crate::loader::paint_bar_waiting(ui, bar, shown.map(|s| s.0), shown.is_some_and(|s| s.1));
    if let Some((f, _)) = shown {
        let text = format!("{}%", (f.clamp(0.0, 1.0) * 100.0).floor() as u32);
        ui.painter().text(pos2(rect.right(), rect.center().y), Align2::RIGHT_CENTER, text, font, pal.weak);
    }
    response
}

/// The time left of the work [`progress`] showed as `bar` (its response),
/// in words, once it can be told: "about 40 s left".
pub fn progress_left(ui: &Ui, bar: &Response) -> Option<String> {
    let now = ui.input(|i| i.time);
    ui.ctx().data(|d| d.get_temp::<crate::loader::Smooth>(bar.id)).and_then(|s| s.left(now)).map(crate::loader::time_left)
}

/// A progress bar of dots drawn over `rect`, without its share: see [`progress`].
pub fn paint_progress(ui: &Ui, rect: Rect, fraction: Option<f32>) {
    crate::loader::paint_bar(ui, Rect::from_center_size(rect.center(), vec2(rect.width(), crate::loader::BAR_H)), fraction);
}

/// The height of a row of a well.
pub const ROW_H: f32 = 32.0;
/// A well's margin at its sides, before the rows' names.
const WELL_PAD_X: f32 = 12.0;
/// How far a row's control stands from the well's edge: as far at the
/// right as at its top and bottom, so that its corners follow the well's
/// (radius: the well's less this).
pub const ROW_INSET: f32 = (ROW_H - theme::CONTROL_H) / 2.0;

/// A well: settings that go together, a shade under the card, a hairline
/// around them. Fill it with [`row`]s.
pub fn well<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let pal = Palette::of(ui);
    egui::Frame::new()
        .fill(pal.well())
        .stroke(Stroke::new(1.0, pal.border))
        // Its corners follow a popover's around it.
        .corner_radius(theme::frame_radius(ui, theme::GROUP_RADIUS))
        .inner_margin(egui::Margin::symmetric(WELL_PAD_X as i8, 0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            // Its controls' corners follow its own, ROW_INSET inside them.
            let r = theme::frame_radius(ui, theme::GROUP_RADIUS);
            theme::nest(ui, r, vec2(ROW_INSET, ROW_INSET));
            add(ui)
        })
        .inner
}

/// A card inside a dialog or panel: a shade under it, a hairline around
/// it, rounded at [`theme::CARD_RADIUS`], its content [`theme::CARD_INSET`]
/// from its edges, the controls in it rounded to follow its corners
/// ([`theme::nest`]). Text in it starts at [`theme::PAD`] (see
/// [`card_item`]).
pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let pal = Palette::of(ui);
    let inset = theme::CARD_INSET;
    egui::Frame::new()
        .fill(pal.well())
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(theme::CARD_RADIUS)
        .inner_margin(egui::Margin::same(inset as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            theme::nest(ui, theme::CARD_RADIUS, vec2(inset, inset));
            add(ui)
        })
        .inner
}

/// A line of a [`card`]: a title and a word under it on the left, from
/// [`theme::PAD`], and `buttons` on the right, as tall as a control, as far
/// from the card's edge at the right as from its top and bottom, so that
/// their corners follow the card's. The title and its word are centred on
/// the buttons' middle line.
pub fn card_item(ui: &mut Ui, title: &str, detail: &str, buttons: impl FnOnce(&mut Ui)) {
    let pal = Palette::of(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), theme::CONTROL_H), Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, format!("{title}, {detail}")));
    let mut right = ui.new_child(UiBuilder::new().max_rect(rect).layout(egui::Layout::right_to_left(egui::Align::Center)));
    buttons(&mut right);
    let used = right.min_rect();
    let text_right = if used.width() > 0.0 { used.left() - theme::PAD } else { rect.right() - theme::PAD + theme::CARD_INSET };
    let left = rect.left() + theme::PAD - theme::CARD_INSET;
    let room = (text_right - left).max(0.0);
    let galley = |text: egui::RichText| egui::WidgetText::from(text).into_galley(ui, Some(egui::TextWrapMode::Truncate), room, egui::TextStyle::Body);
    let name = galley(egui::RichText::new(title).size(13.5).color(pal.text).medium());
    let word = galley(egui::RichText::new(detail).size(11.5).color(pal.weak));
    let h = name.size().y + word.size().y;
    let top = rect.center().y - h / 2.0;
    ui.painter().galley(pos2(left, top), name, pal.text);
    ui.painter().galley(pos2(left, top + h - word.size().y), word, pal.weak);
}

/// A row of a [`well`]: its name on the left, its control on the right, a
/// hairline over it from edge to edge unless it is the first.
pub fn row(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) {
    row_of(ui, label, ROW_H, add);
}

/// A row `height` tall, for a control taller than a field: its name stays
/// level with the top of it.
pub fn row_of(ui: &mut Ui, label: &str, height: f32, add: impl FnOnce(&mut Ui)) {
    let pal = Palette::of(ui);
    let first = ui.cursor().top() <= ui.max_rect().top() + 0.5;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    if !first {
        ui.painter().hline(rect.x_range().expand(12.0), rect.top(), Stroke::new(1.0, pal.border));
    }
    // The control first, from the right; the name in the room it leaves,
    // cut with an ellipsis (whole on hover) in a narrow panel.
    // The control as far from the well's right edge as from the row's top
    // and bottom (ROW_INSET), past the margin the names keep.
    let reach = Rect::from_min_max(rect.min, pos2(rect.right() + WELL_PAD_X - ROW_INSET, rect.bottom()));
    let mut control = ui.new_child(UiBuilder::new().max_rect(reach).layout(egui::Layout::right_to_left(egui::Align::Center)));
    add(&mut control);
    let used = control.min_rect();
    let right = if used.width() > 0.0 { used.left() - ui.spacing().item_spacing.x } else { rect.right() };
    let room = Rect::from_min_max(rect.left_top(), egui::pos2(right.max(rect.left()), rect.top() + ROW_H));
    let mut name = ui.new_child(UiBuilder::new().max_rect(room).layout(egui::Layout::left_to_right(egui::Align::Center)));
    name.add(egui::Label::new(egui::RichText::new(label).size(12.5)).truncate());
}

/// The side of a Position's square, and the height of its row.
pub const POSITION_SIDE: f32 = 84.0;
pub const POSITION_ROW_H: f32 = POSITION_SIDE + 2.0 * ROW_INSET;

/// A place on the map, `at` x west to east and z north to south from 0 to
/// 1: a square showing `picture` (the map under it), a dot where the place
/// is that a click or a drag moves, and X and Z fields beside it. Says
/// whether it changed.
pub fn position(ui: &mut Ui, at: &mut [f64; 2], picture: Option<egui::TextureId>, fields_w: f32) -> bool {
    let pal = Palette::of(ui);
    let mut changed = false;
    // From the right: the fields, then the square.
    ui.allocate_ui_with_layout(vec2(fields_w, POSITION_SIDE), egui::Layout::top_down(egui::Align::Max), |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        for (k, name) in [(0, "X"), (1, "Z")] {
            changed |= ui.add(Field::new(&mut at[k], 0.0..=1.0).text(name).max_decimals(3).width(fields_w)).changed();
        }
    });
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(POSITION_SIDE), Sense::click_and_drag());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Canvas, ui.is_enabled(), tr!("Place on the map")));
    let resp = resp.on_hover_cursor(egui::CursorIcon::Crosshair);
    if let Some(p) = resp.interact_pointer_pos().filter(|_| resp.is_pointer_button_down_on() || resp.clicked()) {
        let to = [((p.x - rect.left()) / rect.width()).clamp(0.0, 1.0) as f64, ((p.y - rect.top()) / rect.height()).clamp(0.0, 1.0) as f64];
        if to != *at {
            *at = to;
            changed = true;
        }
    }
    let r = theme::control_radius(ui);
    let painter = ui.painter_at(rect.expand(6.0));
    painter.rect_filled(rect, r, pal.well());
    match picture {
        Some(tex) => {
            egui::Image::new((tex, rect.size())).corner_radius(r).paint_at(ui, rect);
        }
        None => {
            painter.text(rect.center(), Align2::CENTER_CENTER, tr!("no picture yet"), FontId::proportional(10.5), pal.weak);
        }
    }
    painter.rect_stroke(rect, r, Stroke::new(1.0, pal.border), StrokeKind::Inside);
    let dot = pos2(rect.left() + at[0].clamp(0.0, 1.0) as f32 * rect.width(), rect.top() + at[1].clamp(0.0, 1.0) as f32 * rect.height());
    // A thin cross through the place, then the dot, ringed so that it shows
    // on light and dark ground alike.
    let faint = Stroke::new(1.0, Color32::from_white_alpha(70));
    painter.hline(rect.x_range().shrink(1.0), dot.y, faint);
    painter.vline(dot.x, rect.y_range().shrink(1.0), faint);
    painter.circle(dot, 4.5, pal.accent, Stroke::new(1.5, Color32::WHITE));
    if changed {
        ui.ctx().request_repaint();
    }
    changed
}

/// The name of a setting on the left of its control, in a column `size`
/// wide: at the start of it, as the names of a well's rows and the
/// headings over them (not centred in it, as `ui.add_sized` puts a label);
/// cut with an ellipsis, whole on hover, when longer than the column.
pub fn name_label(ui: &mut Ui, text: impl Into<egui::WidgetText>, size: Vec2) -> Response {
    ui.allocate_ui_with_layout(size, egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_size(size);
        ui.add(egui::Label::new(text).truncate())
    })
    .inner
}

/// A button whose words stay on one line: cut with an ellipsis (whole on
/// hover) where the panel is narrower than they are, rather than folded
/// onto two lines inside it.
pub fn button(ui: &mut Ui, text: impl Into<egui::WidgetText>) -> Response {
    ui.add(egui::Button::new(text).truncate())
}

/// A button that stays down while `on`: off, it looks like a button not
/// pressed (a hairline, no fill); on, it is clearly chosen (lifted in the
/// selection's colour, as a chosen segment of a [`button_group`]). As tall
/// as the controls beside it, rounded as they are. Every toggle button
/// goes through it, so that they all read the same.
pub fn toggle_button(ui: &mut Ui, text: impl Into<egui::WidgetText>, on: bool) -> Response {
    let pal = Palette::of(ui);
    let button = if on {
        egui::Button::new(text).fill(ui.visuals().selection.bg_fill).stroke(Stroke::new(1.0, theme::mix(pal.border, pal.text, 0.45)))
    } else {
        egui::Button::new(text).fill(Color32::TRANSPARENT).stroke(Stroke::new(1.0, pal.control_border()))
    };
    ui.add(button.selected(on).min_size(vec2(0.0, ui.spacing().interact_size.y)).truncate())
}

/// The button that takes an entry out of a list: a bin, dim until
/// pointed at, then in the danger colour on a soft square, with room
/// enough around it to hit (as tall as a control). `what` names it for
/// screen readers and in its tooltip ("Remove the point").
pub fn remove_button(ui: &mut Ui, what: &str) -> Response {
    let pal = Palette::of(ui);
    let side = ui.spacing().interact_size.y.clamp(22.0, 26.0);
    let (rect, response) = ui.allocate_exact_size(vec2(side, side), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), what));
    let lit = response.hovered() || response.has_focus();
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if lit {
            painter.rect_filled(rect, theme::TILE_RADIUS / 2, theme::mix(pal.panel, pal.danger, if response.is_pointer_button_down_on() { 0.22 } else { 0.13 }));
        }
        let ink = if !ui.is_enabled() { pal.weak.gamma_multiply(0.5) } else if lit { pal.danger } else { pal.weak };
        painter.text(rect.center(), Align2::CENTER_CENTER, theme::glyph(Icon::Trash2), FontId::proportional(13.5), ink);
    }
    if response.hovered() && ui.is_enabled() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response.on_hover_text(what)
}

/// A button opening a menu, its words on one line as [`button`]'s.
pub fn menu_button(ui: &mut Ui, text: impl Into<egui::WidgetText>, add: impl FnOnce(&mut Ui)) -> Response {
    egui::containers::menu::MenuButton::from_button(egui::Button::new(text).truncate()).ui(ui, add).0
}

/// A [`menu_button`] for a menu that holds a text or number field (a name
/// to save under, a search, a setting): it closes when clicked outside or
/// by its own commands (`ui.close()`), never when its field is clicked
/// into, as egui's menus do on any click inside them.
pub fn form_menu_button<R>(ui: &mut Ui, text: impl Into<egui::WidgetText>, add: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<Option<R>> {
    let config = egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    let (response, inner) = egui::containers::menu::MenuButton::from_button(egui::Button::new(text).truncate()).config(config).ui(ui, add);
    egui::InnerResponse::new(inner.map(|i| i.inner), response)
}

/// The body of a "save as" menu ([`form_menu_button`]): `title`, a name
/// field typed into as soon as the menu opens, `start` in it selected so
/// that typing replaces it, and Save, or Replace it when `taken` says the
/// name is in use. Enter saves as Save does; Escape closes the menu. The
/// name to save under, trimmed, the frame it is chosen (the menu closed).
pub fn name_prompt(ui: &mut Ui, id: egui::Id, title: &str, start: &str, taken: impl Fn(&str) -> bool) -> Option<String> {
    ui.set_min_width(220.0);
    ui.label(egui::RichText::new(title).size(12.0));
    // Opened this frame when it was not drawn the frame before: the name
    // offered again, focused and selected.
    let pass = ui.ctx().cumulative_pass_nr();
    let last = ui.ctx().data(|d| d.get_temp::<u64>(id.with("drawn")));
    let opened = last.is_none_or(|l| l + 1 < pass);
    ui.ctx().data_mut(|d| d.insert_temp(id.with("drawn"), pass));
    let mut name: String = if opened { start.to_owned() } else { ui.ctx().data(|d| d.get_temp(id)).unwrap_or_default() };
    let mut output = TextEdit::singleline(&mut name).hint_text(tr!("Its name")).desired_width(200.0).show(ui);
    let edit = output.response.clone();
    if opened {
        edit.request_focus();
        let all = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(name.chars().count()));
        output.state.cursor.set_char_range(Some(all));
        output.state.store(ui.ctx(), edit.id);
    }
    let ok = !name.trim().is_empty();
    let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    let label = if taken(name.trim()) { tr!("Replace it") } else { tr!("Save") };
    let save = ui.add_enabled(ok, egui::Button::new(label)).clicked() || (enter && ok);
    ui.ctx().data_mut(|d| d.insert_temp(id, name.clone()));
    if save {
        ui.close();
        return Some(name.trim().to_owned());
    }
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        ui.close();
    }
    None
}

/// A search field: a pill with a magnifier at its left, the text after it,
/// `hint` in it while empty, centred top to bottom. `width` at most (as
/// wide as the room with `f32::INFINITY`). The text is laid inside the
/// pill's straight part, so that, scrolled to its end as it is typed, its
/// start never shows under the rounded edge. The text field's response.
pub fn search(ui: &mut Ui, text: &mut String, hint: &str, width: f32) -> Response {
    search_with(ui, text, hint, width, |edit| edit)
}

/// A [`search`] field whose text field `more` sets up further (the keys it
/// takes, say).
pub fn search_with<'t>(ui: &mut Ui, text: &'t mut String, hint: &str, width: f32, more: impl FnOnce(TextEdit<'t>) -> TextEdit<'t>) -> Response {
    let pal = Palette::of(ui);
    let height = ui.spacing().interact_size.y.max(28.0);
    let w = width.min(ui.available_width()).max(height * 2.0);
    let (rect, _) = ui.allocate_exact_size(vec2(w, height), Sense::hover());
    let back = ui.painter().add(egui::Shape::Noop);
    let icon_x = rect.left() + height * 0.5;
    // The text 9 points clear of the magnifier (7 points across from its
    // middle).
    let inner = Rect::from_min_max(egui::pos2(icon_x + 16.0, rect.top()), egui::pos2(rect.right() - height * 0.45, rect.bottom()));
    // Cut to its own room: scrolled, the text never runs over the magnifier
    // or the pill's ends.
    let mut room = ui.new_child(UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(egui::Align::Center)));
    room.set_clip_rect(inner.intersect(ui.clip_rect()));
    let edit = room.put(
        inner,
        more(
            TextEdit::singleline(text)
                .hint_text(hint)
                .frame(egui::Frame::NONE)
                .margin(egui::Margin::ZERO)
                .align(egui::Align2::LEFT_CENTER)
                .min_size(inner.size())
                .desired_width(inner.width()),
        ),
    );
    let visuals = ui.visuals();
    let stroke = if edit.has_focus() {
        visuals.selection.stroke
    } else if edit.hovered() {
        visuals.widgets.hovered.bg_stroke
    } else {
        visuals.widgets.inactive.bg_stroke
    };
    let fill = visuals.text_edit_bg_color();
    ui.painter().set(back, egui::Shape::Rect(egui::epaint::RectShape::new(rect, theme::PILL, fill, stroke, StrokeKind::Inside)));
    ui.painter().text(egui::pos2(icon_x, rect.center().y), egui::Align2::CENTER_CENTER, theme::glyph(theme::Icon::Search), FontId::proportional(14.0), pal.weak);
    edit
}

/// A select: a pill naming the choice, a chevron at its right, opening a
/// menu of rows. Every select of the app is made here, so they share their
/// padding and their menu's look.
pub fn combo(id: impl egui::AsIdSalt) -> Combo {
    Combo(egui::ComboBox::from_id_salt(id).icon(chevron).popup_style(egui::style::StyleModifier::from(menu_rows)))
}

/// Side padding of a select's pill: the label and the chevron as far from
/// its ends as the label's capitals are from its top and bottom (13-point
/// text in a 26-point pill: 8.3 points, the ends' curve taking about one).
pub const SELECT_PAD_X: f32 = 10.0;

/// [`egui::ComboBox`] with the app's padding (see [`combo`]).
pub struct Combo(egui::ComboBox<'static>);

impl Combo {
    pub fn width(self, width: f32) -> Self {
        Self(self.0.width(width))
    }
    pub fn height(self, height: f32) -> Self {
        Self(self.0.height(height))
    }
    pub fn selected_text(self, text: impl egui::IntoAtoms<'static>) -> Self {
        Self(self.0.selected_text(text))
    }
    pub fn truncate(self) -> Self {
        Self(self.0.truncate())
    }
    /// When the menu closes; a menu with a field (a search) closes only
    /// on a click outside it or by its own `ui.close()`.
    pub fn close_behavior(self, behavior: egui::PopupCloseBehavior) -> Self {
        Self(self.0.close_behavior(behavior))
    }
    pub fn show_ui<R>(self, ui: &mut Ui, menu: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<Option<R>> {
        let pad = ui.spacing().button_padding;
        let inner = ui.scope(|ui| {
            ui.spacing_mut().button_padding.x = SELECT_PAD_X;
            self.0.show_ui(ui, |ui| {
                ui.spacing_mut().button_padding = pad;
                menu(ui)
            })
        });
        inner.inner
    }
}

/// The rows of a select's menu: flat until pointed at, then a faint neutral
/// fill, the chosen one a little stronger, their corners nested in the
/// menu's at its margin.
pub(crate) fn menu_rows(style: &mut egui::Style) {
    let radius = CornerRadius::same(theme::nested(theme::POPUP_RADIUS, style.spacing.menu_margin.leftf()));
    let ink = style.visuals.widgets.noninteractive.fg_stroke.color;
    let high = style.visuals.selection.stroke.width > 1.5;
    let (hover, chosen) = if high { (0.16, 0.24) } else { (0.07, 0.11) };
    let w = &mut style.visuals.widgets;
    for (v, fill) in [(&mut w.inactive, None), (&mut w.hovered, Some(hover)), (&mut w.active, Some(chosen)), (&mut w.open, Some(hover))] {
        v.corner_radius = radius;
        v.bg_stroke = Stroke::NONE;
        if let Some(a) = fill {
            v.weak_bg_fill = ink.gamma_multiply(a);
            v.bg_fill = ink.gamma_multiply(a);
        }
    }
    style.visuals.selection.bg_fill = ink.gamma_multiply(chosen);
    if !high {
        style.visuals.selection.stroke.color = ink;
    }
}

/// The fill of a row of a select's menu drawn by hand, as [`menu_rows`]
/// makes egui's.
pub fn menu_row_fill(ui: &Ui, chosen: bool, pointed: bool) -> Color32 {
    let ink = ui.visuals().widgets.noninteractive.fg_stroke.color;
    let high = ui.visuals().selection.stroke.width > 1.5;
    let (hover, sel) = if high { (0.16, 0.24) } else { (0.07, 0.11) };
    if chosen {
        ink.gamma_multiply(sel)
    } else if pointed {
        ink.gamma_multiply(hover)
    } else {
        Color32::TRANSPARENT
    }
}

/// egui's chevron place, its right tip on the icon's right edge: the
/// chevron as far from the pill's end as the label from its start.
fn chevron(ui: &Ui, rect: Rect, visuals: &egui::style::WidgetVisuals, _open: bool) {
    let s = rect.height().min(rect.width()) * 0.28;
    let c = pos2(rect.right() - s, rect.center().y);
    let stroke = Stroke::new(1.4, visuals.fg_stroke.color.gamma_multiply(0.75));
    ui.painter().line(vec![c + vec2(-s, -s * 0.45), c + vec2(0.0, s * 0.55), c + vec2(s, -s * 0.45)], stroke);
}

// --------------------------------------------------------------- groups --
//
// As shadcn's input and button groups: the parts of one setting joined in
// one outline, a hairline between them, what is not to be edited muted.

/// As tall as every other control (a row of them lines up), a pill.
const GROUP_H: f32 = theme::CONTROL_H;
const GROUP_R: u8 = (GROUP_H / 2.0) as u8;

fn group_fill(pal: &Palette) -> Color32 {
    let c = pal.control();
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 235)
}

/// The rounding of part `k` of `n` joined parts.
fn corners(k: usize, n: usize, r: u8) -> CornerRadius {
    let (first, last) = (k == 0, k + 1 == n);
    CornerRadius {
        nw: if first { r } else { 0 },
        sw: if first { r } else { 0 },
        ne: if last { r } else { 0 },
        se: if last { r } else { 0 },
    }
}

/// The radius of a group of joined parts in `ui`: a pill, or nested in the
/// well around it.
fn group_radius(ui: &Ui) -> u8 {
    theme::control_radius(ui).min(GROUP_R)
}

/// A child of `ui` over `rect` whose widgets draw no frame of their own.
fn bare(ui: &mut Ui, rect: Rect) -> Ui {
    let mut child = ui.new_child(UiBuilder::new().max_rect(rect).layout(egui::Layout::centered_and_justified(egui::Direction::TopDown)));
    let v = child.visuals_mut();
    v.extreme_bg_color = Color32::TRANSPARENT;
    v.text_edit_bg_color = Some(Color32::TRANSPARENT);
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.bg_fill = Color32::TRANSPARENT;
        w.weak_bg_fill = Color32::TRANSPARENT;
        w.bg_stroke = Stroke::NONE;
        w.expansion = 0.0;
    }
    child
}

/// One part of an input group.
pub enum Part<'a> {
    /// Muted words: a unit, a sign, a name.
    Text(&'a str),
    /// A whole number to type or drag: its range, how fast it drags.
    Int(&'a mut i32, RangeInclusive<i32>, f64),
    /// The same, made one of the values it may be once typed in: the
    /// nearest (`snap`), and why, shown a moment under it when it changed.
    Snapped(&'a mut i32, RangeInclusive<i32>, f64, fn(i32) -> i32, &'a str),
    /// A whole number of any size (a seed), its range, how fast it drags;
    /// written from the left, it takes the room the other parts leave.
    Whole(&'a mut i64, RangeInclusive<i64>, f64),
    /// A button showing an icon, with what it does.
    Button(Icon, &'a str),
    /// A chain between two values: linked, they stay equal.
    Link(&'a mut bool),
}

/// `ui.add(drag)`, but a number clicked to be typed in gets the caret at
/// its end instead of being selected whole: a digit typed adds to it rather
/// than replacing it (a double-click, or ⌘A, still selects it all). What is
/// typed counts once it is done (Enter, or the number left): typing 1024
/// does not stop at 1, below the least the number may be, and become that
/// least before the rest is typed.
pub fn drag(ui: &mut Ui, drag: egui::DragValue<'_>) -> Response {
    let response = ui.add(drag.update_while_editing(false).custom_parser(|s| parse_number(s, false)));
    let id = response.id;
    let key = id.with("caret since");
    if ui.memory(|m| m.has_focus(id)) {
        let frame = ui.ctx().cumulative_frame_nr();
        let since = ui.data_mut(|d| *d.get_temp_mut_or_insert_with(key, || frame));
        // egui selects everything over the first frames of the focus.
        if frame <= since + 2
            && let Some(mut state) = TextEdit::load_state(ui.ctx(), id)
            && let Some(range) = state.cursor.char_range()
            && range.primary != range.secondary
        {
            let end = if range.primary.index >= range.secondary.index { range.primary } else { range.secondary };
            state.cursor.set_char_range(Some(egui::text::CCursorRange::one(end)));
            state.store(ui.ctx(), id);
            ui.ctx().request_repaint();
        }
    } else {
        ui.data_mut(|d| d.remove::<u64>(key));
    }
    response
}

/// [`drag`], greyed out unless `enabled`.
pub fn drag_enabled(ui: &mut Ui, enabled: bool, d: egui::DragValue<'_>) -> Response {
    ui.add_enabled_ui(enabled, |ui| drag(ui, d)).inner
}

/// The nearest value a number may be, and why.
pub type Snap<'a> = (fn(i32) -> i32, &'a str);

/// How long what a number became is shown under it.
const NOTE_SECS: f64 = 2.6;

/// A whole number typed as written: what is typed, a key at a time, stays
/// as it is typed (no completion, no bound, no rounding) until it is done
/// — Enter, Tab, or a click elsewhere; Escape drops it. Only then is it
/// read, kept in `range`, and made the nearest value `snap` allows; when
/// that is not what was typed, a note under it says what it became, a
/// moment. Dragged sideways, it changes by `speed` a point. Returns
/// whether the value changed.
#[allow(clippy::too_many_arguments)]
fn number(ui: &mut Ui, rect: Rect, id: egui::Id, value: &mut i64, range: RangeInclusive<i64>, speed: f64, snap: Option<Snap>, align: Align2) -> bool {
    number_in(ui, rect, id, value, range, speed, snap, align, FontId::proportional(12.5))
}

/// A whole number typed as written (see [`number`]) in `rect`, frameless,
/// in `font`: the fields written inline in a sentence (the home screen's).
/// What is typed is kept under `id` while it is typed.
#[allow(clippy::too_many_arguments)]
pub fn number_in(ui: &mut Ui, rect: Rect, id: egui::Id, value: &mut i64, range: RangeInclusive<i64>, speed: f64, snap: Option<Snap>, align: Align2, font: FontId) -> bool {
    number_in_ink(ui, rect, id, value, range, speed, snap, align, font, None)
}

/// [`number_in`], its number written in `ink` when not typed in (the
/// theme's when `None`; a transparent ink leaves it to the caller).
#[allow(clippy::too_many_arguments)]
pub fn number_in_ink(ui: &mut Ui, rect: Rect, id: egui::Id, value: &mut i64, range: RangeInclusive<i64>, speed: f64, snap: Option<Snap>, align: Align2, font: FontId, ink: Option<Color32>) -> bool {
    let pal = Palette::of(ui);
    let edit_id = id.with("edit");
    let mut changed = false;
    let fit = |v: i64| -> i64 {
        let v = v.clamp(*range.start(), *range.end());
        snap.map_or(v, |(s, _)| (s(v as i32) as i64).clamp(*range.start(), *range.end()))
    };
    let editing: Option<String> = ui.data(|d| d.get_temp(id));
    if let Some(mut buffer) = editing {
        let mut child = bare(ui, rect);
        let edit = child.add(TextEdit::singleline(&mut buffer).id(edit_id).frame(egui::Frame::NONE).font(font.clone()).align(align).desired_width(rect.width()));
        if ui.data(|d| d.get_temp::<bool>(id.with("focus")).is_none()) {
            edit.request_focus();
            ui.data_mut(|d| d.insert_temp(id.with("focus"), true));
            // The caret where the number was clicked; all of it chosen
            // when come to with Tab, so that what is typed replaces it.
            let at: Option<egui::Pos2> = ui.data(|d| d.get_temp(id.with("click")));
            let galley = ui.painter().layout_no_wrap(buffer.clone(), font.clone(), pal.text);
            let range = match at {
                Some(p) => egui::text::CCursorRange::one(galley.cursor_from_pos(vec2(p.x - align.anchor_size(align.pos_in_rect(&rect), galley.size()).left(), galley.size().y / 2.0))),
                None => egui::text::CCursorRange::two(galley.begin(), galley.end()),
            };
            let mut state = TextEdit::load_state(ui.ctx(), edit_id).unwrap_or_default();
            state.cursor.set_char_range(Some(range));
            state.store(ui.ctx(), edit_id);
        } else if edit.double_clicked() {
            select_all(ui, edit_id, &buffer);
        }
        let (enter, escape) = ui.input(|i| (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
        if edit.lost_focus() || enter || escape {
            // The key ends the typing, and does nothing else (Enter does
            // not also make the map).
            ui.input_mut(|i| {
                i.consume_key(egui::Modifiers::NONE, egui::Key::Enter);
                i.consume_key(egui::Modifiers::NONE, egui::Key::Escape);
            });
            ui.data_mut(|d| {
                d.remove::<String>(id);
                d.remove::<bool>(id.with("focus"));
                d.remove::<egui::Pos2>(id.with("click"));
            });
            if !escape && let Some(typed) = parse_whole(&buffer) {
                let v = fit(typed);
                if v != typed {
                    let why = if typed > *range.end() && v == *range.end() {
                        tr!("the most it may be").to_owned()
                    } else if typed < *range.start() && v == *range.start() {
                        tr!("the least it may be").to_owned()
                    } else {
                        snap.map_or(String::new(), |(_, why)| why.to_owned())
                    };
                    let now = ui.input(|i| i.time);
                    ui.data_mut(|d| d.insert_temp(id.with("note"), (now, format!("{typed} → {v}  ·  {why}"))));
                }
                if v != *value {
                    *value = v;
                    changed = true;
                }
            }
        } else {
            ui.data_mut(|d| d.insert_temp(id, buffer));
        }
    } else {
        let response = ui.interact(rect, id, Sense::click_and_drag());
        if response.drag_started() {
            ui.data_mut(|d| d.insert_temp(id.with("drag"), *value as f64));
        }
        if response.dragged() {
            let fine = ui.input(|i| i.modifiers.shift);
            let raw: f64 = ui.data(|d| d.get_temp(id.with("drag"))).unwrap_or(*value as f64) + response.drag_delta().x as f64 * speed * if fine { 0.1 } else { 1.0 };
            let raw = raw.clamp(*range.start() as f64, *range.end() as f64);
            ui.data_mut(|d| d.insert_temp(id.with("drag"), raw));
            let v = fit(raw.round() as i64);
            if v != *value {
                *value = v;
                changed = true;
            }
        } else if response.clicked() || (response.has_focus() && !response.dragged()) {
            // Clicked, or come to with Tab: typed in.
            let at = response.interact_pointer_pos().filter(|_| response.clicked());
            ui.data_mut(|d| {
                d.insert_temp(id, value.to_string());
                if let Some(p) = at {
                    d.insert_temp(id.with("click"), p);
                }
            });
            ui.ctx().request_repaint();
        }
        if response.hovered() || response.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        }
        response.widget_info(|| egui::WidgetInfo::drag_value(ui.is_enabled(), *value as f64));
        if ui.is_rect_visible(rect) {
            ui.painter().text(align.pos_in_rect(&rect), align, value.to_string(), font, ink.unwrap_or(if ui.is_enabled() { pal.text } else { pal.weak }));
        }
    }
    // What a number typed became, a moment, under it.
    if let Some((at, note)) = ui.data(|d| d.get_temp::<(f64, String)>(id.with("note"))) {
        let age = ui.input(|i| i.time) - at;
        if age >= NOTE_SECS {
            ui.data_mut(|d| d.remove::<(f64, String)>(id.with("note")));
        } else {
            let still = theme::reduce_motion(ui.ctx());
            let fade = if still { 1.0 } else { ((NOTE_SECS - age) / 0.4).min(1.0) as f32 };
            let layer = egui::LayerId::new(egui::Order::Tooltip, id.with("note layer"));
            let painter = ui.ctx().layer_painter(layer);
            let galley = painter.layout_no_wrap(note, FontId::proportional(11.5), pal.text);
            let pill = Rect::from_min_size(pos2(rect.left() - 4.0, rect.bottom() + 8.0), galley.size() + vec2(18.0, 10.0));
            let back = theme::mix(pal.panel.to_opaque(), pal.text, if pal.dark { 0.08 } else { 0.0 });
            painter.rect_filled(pill.translate(vec2(0.0, 2.0)).expand(1.0), theme::PILL, Color32::from_black_alpha(if pal.dark { 90 } else { 28 }).gamma_multiply(fade));
            painter.rect(pill, theme::PILL, back.gamma_multiply(fade), Stroke::new(1.0, pal.control_border().gamma_multiply(fade)), StrokeKind::Inside);
            painter.galley(pill.min + vec2(9.0, 5.0), galley, pal.text.gamma_multiply(fade));
            if still {
                ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(NOTE_SECS - age));
            } else if age < NOTE_SECS - 0.4 {
                ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(NOTE_SECS - 0.4 - age));
            } else {
                ui.ctx().request_repaint();
            }
        }
    }
    changed
}

/// A whole number as people write it: `1024`, `1 024`, `1,024`, `-64`,
/// `1024.4` or `12,5` (rounded), `4*256`.
fn parse_whole(s: &str) -> Option<i64> {
    parse_number(s, true).filter(|v| v.abs() < 9.0e15).map(|v| v.round() as i64)
}

/// Parts joined in one outline, as one control. Returns whether a value
/// changed, and the index of a button clicked.
pub fn input_group(ui: &mut Ui, id: &str, parts: &mut [Part]) -> (bool, Option<usize>) {
    input_group_wide(ui, id, parts, None)
}

/// [`input_group`] `width` wide when given: its whole number (else its
/// line of text) takes the room left.
pub fn input_group_wide(ui: &mut Ui, id: &str, parts: &mut [Part], width: Option<f32>) -> (bool, Option<usize>) {
    let pal = Palette::of(ui);
    let font = FontId::proportional(12.5);
    let gr = group_radius(ui);
    let mut widths: Vec<f32> = parts
        .iter()
        .map(|p| match p {
            Part::Text(t) => ui.painter().layout_no_wrap((*t).to_owned(), font.clone(), pal.weak).size().x + 24.0,
            Part::Int(..) | Part::Snapped(..) => 66.0,
            Part::Whole(..) => 80.0,
            Part::Button(..) | Part::Link(_) => GROUP_H + 4.0,
        })
        .collect();
    if let Some(w) = width {
        let room = w - widths.iter().sum::<f32>();
        if room > 0.0
            && let Some(k) = parts.iter().position(|p| matches!(p, Part::Whole(..)))
        {
            widths[k] += room;
        }
    }
    let (rect, _) = ui.allocate_exact_size(vec2(widths.iter().sum(), GROUP_H), Sense::hover());
    let painter = ui.painter().clone();
    painter.rect_filled(rect, gr, group_fill(&pal));
    let n = parts.len();
    let (mut changed, mut clicked) = (false, None);
    let mut x = rect.min.x;
    for (k, (part, w)) in parts.iter_mut().zip(&widths).enumerate() {
        let seg = Rect::from_min_size(pos2(x, rect.min.y), vec2(*w, GROUP_H));
        match part {
            Part::Text(t) => {
                painter.rect_filled(seg, corners(k, n, gr), theme::mix(pal.control(), pal.text, 0.045));
                painter.text(seg.center(), Align2::CENTER_CENTER, *t, font.clone(), pal.weak);
            }
            Part::Int(v, range, speed) => {
                let mut w = **v as i64;
                if number(ui, seg.shrink2(vec2(4.0, 3.0)), egui::Id::unique((id, k, "number")), &mut w, *range.start() as i64..=*range.end() as i64, *speed, None, Align2::CENTER_CENTER) {
                    **v = w as i32;
                    changed = true;
                }
            }
            Part::Snapped(v, range, speed, snap, why) => {
                let mut w = **v as i64;
                if number(ui, seg.shrink2(vec2(4.0, 3.0)), egui::Id::unique((id, k, "number")), &mut w, *range.start() as i64..=*range.end() as i64, *speed, Some((*snap, *why)), Align2::CENTER_CENTER) {
                    **v = w as i32;
                    changed = true;
                }
            }
            Part::Whole(v, range, speed) => {
                changed |= number(ui, seg.shrink2(vec2(10.0, 3.0)), egui::Id::unique((id, k, "number")), v, range.clone(), *speed, None, Align2::LEFT_CENTER);
            }
            Part::Button(icon, tip) => {
                let r = ui.interact(seg, egui::Id::unique((id, k)), Sense::click()).on_hover_text(*tip);
                r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, *tip));
                if r.hovered() {
                    painter.rect_filled(seg, corners(k, n, gr), theme::mix(pal.control(), pal.text, 0.08));
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                painter.text(seg.center(), Align2::CENTER_CENTER, theme::glyph(*icon).to_string(), FontId::proportional(13.5), pal.text);
                if r.clicked() {
                    clicked = Some(k);
                }
            }
            Part::Link(on) => {
                let tip = if **on { tr!("Linked: both sides stay equal") } else { tr!("Unlinked: each side set apart") };
                let r = ui.interact(seg, egui::Id::unique((id, k, "link")), Sense::click()).on_hover_text(tip);
                r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, **on, tr!("Link the sides")));
                if r.hovered() {
                    painter.rect_filled(seg, corners(k, n, gr), theme::mix(pal.control(), pal.text, 0.08));
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                let (icon, ink) = if **on { (Icon::Link, theme::accent()) } else { (Icon::Unlink, pal.weak) };
                painter.text(seg.center(), Align2::CENTER_CENTER, theme::glyph(icon).to_string(), FontId::proportional(13.5), ink);
                if r.clicked() {
                    **on = !**on;
                    clicked = Some(k);
                }
            }
        }
        if k > 0 {
            painter.vline(x, seg.y_range(), Stroke::new(1.0, pal.border));
        }
        x += w;
    }
    painter.rect_stroke(rect, gr, Stroke::new(1.0, pal.border), StrokeKind::Inside);
    (changed, clicked)
}

/// A size of two sides in blocks, `w × d`, with a chain between them:
/// linked (as it is at first, remembered under `id`), typing one sets the
/// other to it. `snap` makes each side one it may be. True when either
/// changed.
pub fn size_pair(ui: &mut Ui, id: &str, w: &mut i32, d: &mut i32, range: RangeInclusive<i32>, snap: fn(i32) -> i32, why: &str) -> bool {
    let key = egui::Id::unique((id, "linked"));
    let mut linked = ui.data_mut(|m| *m.get_persisted_mut_or(key, true));
    let (was_w, was_d) = (*w, *d);
    let (mut nw, mut nd) = (*w, *d);
    let (changed, clicked) = input_group(
        ui,
        id,
        &mut [
            Part::Snapped(&mut nw, range.clone(), 64.0, snap, why),
            Part::Link(&mut linked),
            Part::Snapped(&mut nd, range, 64.0, snap, why),
            Part::Text(tr!("blocks")),
        ],
    );
    ui.data_mut(|m| m.insert_persisted(key, linked));
    let (w2, d2) = link_sides(linked, (was_w, was_d), (nw, nd), clicked == Some(1));
    *w = w2;
    *d = d2;
    changed || (w2, d2) != (was_w, was_d)
}

/// Two sides after an edit: linked, the side that changed sets the other
/// (the width when both did); linking them makes the depth the width.
pub fn link_sides(linked: bool, was: (i32, i32), now: (i32, i32), just_linked: bool) -> (i32, i32) {
    if !linked {
        return now;
    }
    if now.0 != was.0 || just_linked {
        (now.0, now.0)
    } else if now.1 != was.1 {
        (now.1, now.1)
    } else {
        now
    }
}

/// A segmented control: choices side by side in a pill, those `on` raised
/// in a pill of their own; one under the other where they are too wide for
/// the room there is. Returns the one clicked.
pub fn button_group(ui: &mut Ui, id: &str, labels: &[&str], on: &[bool]) -> Option<usize> {
    button_group_named(ui, id, labels, labels, on)
}

/// A [`button_group`] of many choices: in one row where it fits, else in
/// rows of as many as fit (the same number in each but the last), rather
/// than all stacked. The choice clicked, by its index in `labels`.
pub fn button_rows(ui: &mut Ui, id: &str, labels: &[&str], on: &[bool]) -> Option<usize> {
    let font = FontId::proportional(12.5);
    let widths: Vec<f32> = labels.iter().map(|t| ui.painter().layout_no_wrap((*t).to_owned(), font.clone(), Color32::WHITE).size().x + 26.0).collect();
    let room = ui.available_width() - 6.0;
    // The most per row such that every row fits.
    let per_row = (1..=labels.len()).rev().find(|n| widths.chunks(*n).all(|c| c.iter().sum::<f32>() <= room)).unwrap_or(1);
    let mut clicked = None;
    for (r, (names, ons)) in labels.chunks(per_row).zip(on.chunks(per_row)).enumerate() {
        if r > 0 {
            ui.add_space(2.0);
        }
        if let Some(k) = button_group(ui, &format!("{id} {r}"), names, ons) {
            clicked = Some(r * per_row + k);
        }
    }
    clicked
}

/// A [`button_group`] whose choices show `labels` (icons, say) and are
/// named `names` for the screen reader and under the pointer.
pub fn button_group_named(ui: &mut Ui, id: &str, labels: &[&str], names: &[&str], on: &[bool]) -> Option<usize> {
    let pal = Palette::of(ui);
    let font = FontId::proportional(12.5);
    let mut galleys: Vec<_> = labels.iter().map(|t| ui.painter().layout_no_wrap((*t).to_owned(), font.clone(), pal.text)).collect();
    let mut widths: Vec<f32> = galleys.iter().map(|g| g.size().x + 26.0).collect();
    const INSET: f32 = 3.0;
    let seg_h = GROUP_H - 2.0 * INSET;
    let stacked = widths.len() > 1 && widths.iter().sum::<f32>() + 2.0 * INSET > ui.available_width();
    let size = if stacked {
        // As wide as the room: a choice longer than it is cut with an
        // ellipsis (its whole name stays the button's).
        let w = (ui.available_width() - 2.0 * INSET).max(24.0);
        for (g, t) in galleys.iter_mut().zip(labels) {
            if g.size().x + 12.0 > w {
                let mut job = egui::text::LayoutJob::simple_singleline((*t).to_owned(), font.clone(), pal.text);
                job.wrap = egui::text::TextWrapping::truncate_at_width(w - 12.0);
                *g = ui.painter().layout_job(job);
            }
        }
        widths.iter_mut().for_each(|x| *x = w);
        vec2(w + 2.0 * INSET, seg_h * widths.len() as f32 + 2.0 * INSET)
    } else {
        vec2(widths.iter().sum::<f32>() + 2.0 * INSET, GROUP_H)
    };
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter().clone();
    let gr = group_radius(ui);
    painter.rect(rect, gr, if pal.dark { pal.well() } else { pal.header }, Stroke::new(1.0, pal.border), StrokeKind::Inside);
    let mut clicked = None;
    let mut x = rect.min.x + INSET;
    for (k, (galley, w)) in galleys.into_iter().zip(&widths).enumerate() {
        let seg = if stacked {
            Rect::from_min_size(pos2(rect.min.x + INSET, rect.min.y + INSET + seg_h * k as f32), vec2(*w, seg_h))
        } else {
            Rect::from_min_size(pos2(x, rect.min.y + INSET), vec2(*w, seg_h))
        };
        let pressed = on.get(k).copied().unwrap_or(false);
        // Its own in the Ui it is in: the same settings shown twice (Tool
        // Settings and a layer's dialog) are two controls, each answering
        // its clicks.
        let mut r = ui.interact(seg, ui.make_persistent_id((id, k)), Sense::click());
        let name = names.get(k).copied().unwrap_or(labels[k]);
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, pressed, name));
        if name != labels[k] {
            r = r.on_hover_text(name);
        }
        if pressed {
            let lifted = if pal.dark { theme::mix(pal.control(), pal.text, 0.07) } else { Color32::WHITE };
            painter.rect(seg, theme::nested(gr, INSET), lifted, Stroke::new(1.0, if pal.dark { pal.control_border() } else { pal.border }), StrokeKind::Inside);
        } else if r.hovered() {
            painter.rect_filled(seg, theme::nested(gr, INSET), theme::mix(pal.well(), pal.text, 0.06));
        }
        if r.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let ink = if pressed { pal.text } else { pal.weak };
        painter.galley_with_override_text_color(seg.center() - galley.size() / 2.0, galley, ink);
        if r.clicked() {
            clicked = Some(k);
            crate::sounds::play(crate::sounds::Cue::Select);
        }
        x += w;
    }
    clicked
}


#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    /// A seed is a number typed in after a dice, with no track: a click on
    /// the field's left end does not slide it, the dice draws another seed.
    #[test]
    fn a_seed_is_typed_not_slid() {
        let mut h = Harness::builder().with_size(vec2(320.0, 60.0)).with_accessibility_check(false).build_ui_state(
            |ui, v: &mut u32| {
                theme::install(ui.ctx());
                ui.horizontal(|ui| seed(ui, v, 99_999, 200.0));
            },
            1234u32,
        );
        h.run_steps(2);
        let dice = h.get_by_label("Another seed").rect();
        let at = egui::pos2(dice.left() - 150.0, dice.center().y);
        h.hover_at(at);
        h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() });
        h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() });
        h.run_steps(2);
        assert_eq!(*h.state(), 1234, "no track to slide along");
        h.key_press(egui::Key::Escape);
        h.run_steps(2);
        h.get_by_label("Another seed").click();
        h.run_steps(2);
        let next = *h.state();
        assert!(next != 1234 && next <= 99_999, "another seed: {next}");
        assert_eq!(next as f64, next_seed(1234.0, 99_999.0));
    }

/// A ground to show under a Position in the tests: a few hills.
    fn hills(ctx: &egui::Context) -> egui::TextureHandle {
        let n = 96;
        let px: Vec<Color32> = (0..n * n)
            .map(|i| {
                let (x, z) = ((i % n) as f32 / n as f32, (i / n) as f32 / n as f32);
                let h = (-((x - 0.3).powi(2) + (z - 0.35).powi(2)) * 18.0).exp() + 0.7 * (-((x - 0.7).powi(2) + (z - 0.65).powi(2)) * 12.0).exp();
                let g = (40.0 + 200.0 * h.min(1.0)) as u8;
                Color32::from_rgb(g, g, g)
            })
            .collect();
        ctx.load_texture("hills", egui::ColorImage { size: [n, n], source_size: vec2(n as f32, n as f32), pixels: px }, Default::default())
    }

    /// A click on a Position's square puts the place under the pointer; a
    /// drag carries it along, held within the map; its X field types it.
    #[test]
    fn a_position_moves_with_a_click_or_a_drag() {
        let mut h = Harness::builder().with_size(vec2(360.0, 120.0)).with_accessibility_check(false).build_ui_state(
            |ui, at: &mut [f64; 2]| {
                theme::install(ui.ctx());
                well(ui, |ui| row_of(ui, "Centre", POSITION_ROW_H, |ui| {
                    position(ui, at, None, 90.0);
                }));
            },
            [0.5, 0.5],
        );
        h.run_steps(2);
        let sq = h.get_by_label("Place on the map").rect();
        assert!((sq.width() - POSITION_SIDE).abs() < 0.5 && (sq.height() - POSITION_SIDE).abs() < 0.5, "{sq:?}");
        let press = |h: &mut Harness<'_, [f64; 2]>, at: egui::Pos2, down: bool| h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: down, modifiers: Default::default() });
        let at = sq.lerp_inside(vec2(0.25, 0.75));
        h.hover_at(at);
        press(&mut h, at, true);
        press(&mut h, at, false);
        h.run_steps(2);
        let [x, z] = *h.state();
        assert!((x - 0.25).abs() < 0.02 && (z - 0.75).abs() < 0.02, "clicked: {x}, {z}");
        // Dragged out past the square's right edge: held at x = 1.
        let from = sq.lerp_inside(vec2(0.5, 0.5));
        h.hover_at(from);
        press(&mut h, from, true);
        h.run_steps(1);
        for k in 1..=6 {
            h.hover_at(from + vec2(k as f32 * 20.0, -k as f32 * 2.0));
            h.run_steps(1);
        }
        press(&mut h, from + vec2(120.0, -12.0), false);
        h.run_steps(2);
        let [x, z] = *h.state();
        assert!(x == 1.0 && (z - (0.5 - 12.0 / POSITION_SIDE as f64)).abs() < 0.03, "dragged: {x}, {z}");
    }

    /// A Position in a well over a few hills, light and dark. Needs a GPU:
    /// runs with MASSIF_SNAPSHOT_DIR (MASSIF_SNAPSHOT_PPP for the scale).
    #[test]
    fn a_position_renders() {
        let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(std::path::PathBuf::from) else {
            return;
        };
        let ppp: f32 = std::env::var("MASSIF_SNAPSHOT_PPP").ok().and_then(|v| v.parse().ok()).unwrap_or(2.0);
        for (name, dark) in [("light", false), ("dark", true)] {
            let mut tex = None;
            let mut h = Harness::builder().with_size(vec2(360.0, 190.0)).with_pixels_per_point(ppp).with_accessibility_check(false).wgpu().build_ui(move |ui| {
                theme::install(ui.ctx());
                ui.ctx().set_theme(if dark { egui::Theme::Dark } else { egui::Theme::Light });
                let pal = Palette::of(ui);
                ui.painter().rect_filled(ui.max_rect(), 0, pal.panel);
                let t = tex.get_or_insert_with(|| hills(ui.ctx())).id();
                egui::Frame::new().inner_margin(16).show(ui, |ui| {
                    well(ui, |ui| {
                        let (mut a, mut b, mut c) = ([0.3, 0.35], [0.7, 0.65], 0.6);
                        row_of(ui, "Centre", POSITION_ROW_H, |ui| {
                            position(ui, &mut a, Some(t), 90.0);
                        });
                        row(ui, "Size", |ui| {
                            ui.add(Field::new(&mut c, 0.0..=1.0).width(150.0));
                        });
                        let _ = &mut b;
                    });
                });
            });
            h.run_steps(3);
            h.render().unwrap().save(dir.join(format!("position-{name}.png"))).unwrap();
        }
    }

    /// The text of a field sits in its middle, top to bottom: a text field,
    /// a search field, at 1× and 2×.
    #[test]
    fn text_fields_centre_their_text() {
        use egui_kittest::kittest::NodeT;
        for ppp in [1.0, 2.0] {
            let mut h = Harness::builder().with_size(vec2(320.0, 120.0)).with_pixels_per_point(ppp).with_accessibility_check(false).build_ui_state(
                |ui, s: &mut (String, String)| {
                    theme::install(ui.ctx());
                    ui.add(TextEdit::singleline(&mut s.0).desired_width(200.0));
                    search(ui, &mut s.1, "Search", 200.0);
                },
                ("Generated World".to_owned(), "dirt".to_owned()),
            );
            h.run_steps(3);
            let mut seen = 0;
            for field in h.query_all_by_role(egui::accesskit::Role::TextInput) {
                let outer = field.rect();
                for child in field.children() {
                    if child.accesskit_node().role() != egui::accesskit::Role::TextRun {
                        continue;
                    }
                    let Some(b) = child.accesskit_node().bounding_box() else { continue };
                    let text = Rect::from_min_max(pos2(b.x0 as f32, b.y0 as f32), pos2(b.x1 as f32, b.y1 as f32)) / ppp;
                    seen += 1;
                    let off = text.center().y - outer.center().y;
                    eprintln!("{ppp}x: field {outer:?}, text {text:?}, {off:+.2}");
                    assert!(off.abs() <= 0.5, "{ppp}x: the text {off:+.2} points off the middle of its field");
                    assert!(outer.height() <= 28.5, "{ppp}x: a field {} high, as high as a control", outer.height());
                }
            }
            assert!(seen >= 2, "{seen} texts");
        }
    }

    /// A digit typed into a number clicked to be typed in adds to it.
    #[test]
    fn typing_into_a_number_adds_to_it() {
        let mut h = Harness::builder().with_size(vec2(240.0, 80.0)).with_accessibility_check(false).build_ui_state(
            |ui, value: &mut i32| {
                drag(ui, egui::DragValue::new(value));
            },
            63,
        );
        h.run();
        h.get_by_role(egui::accesskit::Role::SpinButton).click();
        h.run();
        h.get_by_role(egui::accesskit::Role::SpinButton).type_text("5");
        h.run();
        h.key_press(egui::Key::Enter);
        h.run();
        assert_eq!(*h.state(), 635, "the digit went after the number");
    }

    /// A number with a least value typed in from scratch: nothing changes
    /// while it is typed, and what was typed is what it becomes (the size
    /// of a new map once jumped to 128 at the first digit).
    #[test]
    fn typing_a_number_waits_for_the_end() {
        let mut h = Harness::builder().with_size(vec2(240.0, 80.0)).with_accessibility_check(false).build_ui_state(
            |ui, value: &mut i32| {
                drag(ui, egui::DragValue::new(value).range(128..=65536));
            },
            2048,
        );
        h.run();
        h.get_by_role(egui::accesskit::Role::SpinButton).click();
        h.run();
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.run();
        h.get_by_role(egui::accesskit::Role::SpinButton).type_text("1");
        h.run();
        assert_eq!(*h.state(), 2048, "nothing changes while typing");
        h.get_by_role(egui::accesskit::Role::SpinButton).type_text("024");
        h.run();
        h.key_press(egui::Key::Enter);
        h.run();
        assert_eq!(*h.state(), 1024);
    }

    /// The same in a field: the caret where the number was clicked.
    #[test]
    fn typing_into_a_field_goes_where_clicked() {
        let mut h = Harness::builder().with_size(vec2(90.0, 40.0)).with_accessibility_check(false).build_ui_state(
            |ui, value: &mut f32| {
                ui.add(Field::new(value, 0.0..=1000.0).max_decimals(0).width(80.0));
            },
            24.0,
        );
        h.run();
        let rect = h.get_by_role(egui::accesskit::Role::Slider).rect();
        // After the last digit (the value sits at the right end).
        let p = egui::pos2(rect.right() - 4.0, rect.center().y);
        h.event(egui::Event::PointerMoved(p));
        h.step();
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton {
                pos: p,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            h.step();
        }
        h.run();
        h.get_by_role(egui::accesskit::Role::TextInput).type_text("5");
        h.run();
        h.key_press(egui::Key::Enter);
        h.run();
        assert_eq!(*h.state(), 245.0);
    }

    /// A field of `range` holding `value`, `width` wide, clicked on its
    /// number to be typed in.
    fn field_typed_in(value: f32, range: RangeInclusive<f32>, width: f32) -> Harness<'static, f32> {
        let mut h = Harness::builder().with_size(vec2(width + 20.0, 40.0)).with_accessibility_check(false).build_ui_state(
            move |ui, value: &mut f32| {
                ui.add(Field::new(value, range.clone()).width(width));
            },
            value,
        );
        h.run();
        let rect = h.get_by_role(egui::accesskit::Role::Slider).rect();
        let p = egui::pos2(rect.right() - 4.0, rect.center().y);
        h.event(egui::Event::PointerMoved(p));
        h.step();
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
            h.step();
        }
        h.run();
        h
    }

    /// ⌘A (Ctrl+A) in a field typed in chooses all of it: what is typed
    /// then replaces it.
    #[test]
    fn select_all_in_a_field_replaces_it() {
        let mut h = field_typed_in(2.36, 0.0..=10.0, 200.0);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.run();
        h.get_by_role(egui::accesskit::Role::TextInput).type_text("7");
        h.run();
        h.key_press(egui::Key::Enter);
        h.run();
        assert_eq!(*h.state(), 7.0);
    }

    /// A comma is a decimal point, and a little sum is worked out.
    #[test]
    fn a_field_reads_commas_and_sums() {
        for (typed, want) in [("12,5", 12.5), ("2*16", 32.0), ("(10 + 6) / 4", 4.0), ("-3", -3.0), ("1 000", 100.0), ("abc", 50.0)] {
            let mut h = field_typed_in(50.0, -10.0..=100.0, 200.0);
            h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
            h.run();
            h.get_by_role(egui::accesskit::Role::TextInput).type_text(typed);
            h.run();
            h.key_press(egui::Key::Enter);
            h.run();
            assert_eq!(*h.state(), want, "{typed}");
        }
    }

    /// Nothing is kept in range or rewritten while it is typed: only once
    /// it is done, kept in range then.
    #[test]
    fn a_field_waits_for_the_end_of_the_typing() {
        let mut h = field_typed_in(50.0, 20.0..=100.0, 200.0);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.run();
        h.get_by_role(egui::accesskit::Role::TextInput).type_text("1");
        h.run();
        assert_eq!(*h.state(), 50.0, "nothing changes while typing");
        assert_eq!(h.get_by_role(egui::accesskit::Role::TextInput).value().as_deref(), Some("1"), "the 1 stays a 1, under the least");
        h.get_by_role(egui::accesskit::Role::TextInput).type_text("5");
        h.run();
        h.key_press(egui::Key::Enter);
        h.run();
        assert_eq!(*h.state(), 20.0, "15 became the least once done");
        let mut h = field_typed_in(50.0, 20.0..=100.0, 200.0);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.get_by_role(egui::accesskit::Role::TextInput).type_text("64");
        h.run();
        h.key_press(egui::Key::Enter);
        h.run();
        assert_eq!(*h.state(), 64.0);
    }

    /// Escape drops what was typed, and the key goes no further.
    #[test]
    fn escape_drops_the_typing() {
        let mut h = field_typed_in(50.0, 0.0..=100.0, 200.0);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.get_by_role(egui::accesskit::Role::TextInput).type_text("9");
        h.run();
        h.key_press(egui::Key::Escape);
        h.run();
        assert_eq!(*h.state(), 50.0);
        assert!(h.query_by_role(egui::accesskit::Role::TextInput).is_none(), "no longer typed in");
    }

    /// The box a number is typed in, and the value shown, stay clear of
    /// the track at every width and size of the interface: the thumb at
    /// the top of the range ends at least 6 points short of either.
    #[test]
    fn the_value_never_touches_the_track() {
        for width in [60.0, 90.0, 120.0, 150.0, 200.0, 320.0] {
            for named in [false, true] {
                let mut v = 0.0f32;
                let l = Field::new(&mut v, 0.0..=1000.0).max_decimals(2);
                let l = if named { l.text("Height") } else { l };
                let ctx = egui::Context::default();
                let mut out = None;
                ctx.run_ui(egui::RawInput::default(), |_| {}).textures_delta.clear();
                ctx.run_ui(egui::RawInput::default(), |ui| {
                    let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(width, 24.0));
                    out = Some(l.layout(ui, rect, 0.0));
                })
                .textures_delta
                .clear();
                let g = out.unwrap();
                if !g.has_track {
                    continue;
                }
                let thumb_edge = g.x1 + THUMB;
                assert!(g.value.left() - thumb_edge >= 12.0, "{width} {named}: value {:?}, thumb to {thumb_edge}", g.value);
                assert!(g.edit.left() - thumb_edge >= 6.0, "{width} {named}: edit {:?}, thumb to {thumb_edge}", g.edit);
                assert!(g.edit.width() >= VALUE_MIN, "{width} {named}: an edit {} wide", g.edit.width());
            }
        }
    }

    #[test]
    fn numbers_are_read_as_written() {
        assert_eq!(parse_number("12,5", false), Some(12.5));
        assert_eq!(parse_number("1,024", true), Some(1024.0));
        assert_eq!(parse_number("1,5", true), Some(1.5));
        assert_eq!(parse_number("−4", false), Some(-4.0));
        assert_eq!(parse_number("3×4", false), Some(12.0));
        assert_eq!(parse_number("2+", false), None);
        assert_eq!(parse_number("1/0", false), None);
        assert_eq!(parse_percent("12,5 %"), Some(0.125));
        assert_eq!(parse_whole("4*256"), Some(1024));
    }

    /// Progress bars as the busy dialog shows them, at 0, 27 and 100 % and
    /// with no end known, light and dark, in high contrast and not, and the
    /// bar in one, two and three rows of dots to compare. Needs a GPU: runs
    /// with MASSIF_SNAPSHOT_DIR (MASSIF_SNAPSHOT_PPP for the scale).
    #[test]
    fn progress_bars_render() {
        let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(std::path::PathBuf::from) else {
            return;
        };
        let ppp: f32 = std::env::var("MASSIF_SNAPSHOT_PPP").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0);
        for (name, dark, high, still) in [("light", false, false, false), ("dark", true, false, false), ("light-high", false, true, false), ("dark-high", true, true, false), ("dark-still", true, false, true)] {
            let mut h = Harness::builder().with_size(vec2(420.0, 470.0)).with_pixels_per_point(ppp).with_accessibility_check(false).wgpu().build_ui(move |ui| {
                theme::install(ui.ctx());
                ui.ctx().set_theme(if dark { egui::Theme::Dark } else { egui::Theme::Light });
                theme::set_access(ui.ctx(), high, still);
                let pal = Palette::of(ui);
                ui.painter().rect_filled(ui.max_rect(), 0, pal.app_bg);
                egui::Frame::new().fill(pal.panel).corner_radius(theme::WINDOW_RADIUS).inner_margin(20).show(ui, |ui| {
                    ui.set_width(360.0);
                    for f in [Some(0.0), Some(0.27), Some(1.0), None] {
                        ui.horizontal(|ui| {
                            crate::loader::loader(ui, 16.0);
                            ui.label(egui::RichText::new("Automatic biomes over the whole map").strong());
                        });
                        ui.add_space(6.0);
                        progress(ui, f, ui.available_width());
                        ui.add_space(14.0);
                    }
                    ui.label(egui::RichText::new("One, two and three rows, at 27 %").size(11.0).color(pal.weak));
                    for rows in 1..=3 {
                        let hgt = rows as f32 * (crate::loader::BAR_DOT + crate::loader::BAR_GAP) - crate::loader::BAR_GAP;
                        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), hgt), Sense::hover());
                        crate::loader::paint_bar(ui, r, Some(0.27));
                        ui.add_space(8.0);
                    }
                });
            });
            for _ in 0..25 {
                h.step();
            }
            h.render().unwrap().save(dir.join(format!("progress-{name}-{ppp}x.png"))).unwrap();
        }
    }
}
