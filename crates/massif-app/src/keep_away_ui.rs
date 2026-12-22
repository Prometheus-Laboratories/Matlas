//! "Keep away from…" in the interface: what a brush, Populate or the
//! selection keeps away from (see `massif_core::keep_away`), and how far.

use crate::theme::{self, Icon, Palette};
use egui::{Align, RichText, Ui};
use massif_core::registry::Registry;

/// The distinct blocks the structures of the map set (their ids, without
/// their properties), most used first: what "Keep away from…" offers.
pub fn structure_blocks(structures: &[std::sync::Arc<massif_core::structures::Structure>]) -> Vec<String> {
    let mut count: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for s in structures {
        let mut used = vec![0usize; s.palette.len()];
        for sec in &s.sections {
            for &(_, k) in &sec.blocks {
                if let Some(u) = used.get_mut(k as usize) {
                    *u += 1;
                }
            }
        }
        for (state, n) in s.palette.iter().zip(used) {
            if n > 0 && !massif_core::objects::is_nothing(state) {
                let name = state.split('[').next().unwrap_or(state);
                *count.entry(name.to_owned()).or_default() += n;
            }
        }
    }
    let mut out: Vec<(String, usize)> = count.into_iter().collect();
    out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    out.into_iter().map(|(name, _)| name).collect()
}

/// The name of something a brush keeps away from.
pub fn near_name(n: &massif_core::keep_away::Near, reg: &Registry) -> String {
    use massif_core::keep_away::Near;
    match n {
        Near::Column(m) => crate::panels::match_name(m, reg),
        Near::Structures => tr!("Any structure").to_owned(),
        Near::Block(b) if b.contains(':') => b.rsplit(':').next().unwrap_or(b).replace('_', " "),
        Near::Block(b) => tr!("Any {word}", word = b),
    }
}

/// Words that name a family of blocks, offered first.
const BLOCK_WORDS: [&str; 6] = ["fence", "wall", "path", "door", "bed", "torch"];

/// The "Keep away from…" settings: what the brush, Populate or the
/// selection keeps away from, how far, and over how many blocks it comes
/// back. `blocks` are those the map's structures set (see
/// [`structure_blocks`]).
pub fn keep_away_editor(ui: &mut Ui, keep: &mut Option<massif_core::keep_away::KeepAway>, reg: &Registry, blocks: &dyn Fn() -> Vec<String>, id: &str, toggle: bool) {
    editor(ui, keep, reg, blocks, id, toggle, false);
}

/// The "Only nearby" settings, the inverse of "Keep away from…": the brush
/// acts only within the distance of what is chosen, fading out over the
/// soft edge beyond.
pub fn only_near_editor(ui: &mut Ui, near: &mut Option<massif_core::keep_away::KeepAway>, reg: &Registry, blocks: &dyn Fn() -> Vec<String>, id: &str) {
    editor(ui, near, reg, blocks, id, true, true);
}

fn editor(ui: &mut Ui, keep: &mut Option<massif_core::keep_away::KeepAway>, reg: &Registry, blocks: &dyn Fn() -> Vec<String>, id: &str, toggle: bool, nearby: bool) {
    use massif_core::keep_away::{KeepAway, Near};
    let pal = Palette::of(ui);
    if toggle {
        let mut on = keep.is_some();
        let (label, help) = if nearby {
            (tr!("only nearby"), tr!("Act only near these: water, a terrain, a layer or a structure's blocks."))
        } else {
            (tr!("keep away from"), tr!("Do nothing near these: a structure's fences or paths, water, a terrain or a layer."))
        };
        if crate::widgets::checkbox(ui, &mut on, label)
            .on_hover_text(help)
            .changed()
        {
            *keep = on.then(KeepAway::default);
        }
    } else if keep.is_none() {
        *keep = Some(KeepAway::default());
    }
    let Some(k) = keep else { return };
    ui.horizontal_wrapped(|ui| {
        if toggle {
            ui.add_space(20.0);
        }
        let mut remove = None;
        for (i, n) in k.near.iter().enumerate() {
            let text = format!("{}  {}", near_name(n, reg), theme::glyph(Icon::X));
            if ui.add(egui::Button::new(RichText::new(text).size(11.5)).corner_radius(theme::PILL)).on_hover_text(tr!("Remove")).clicked() {
                remove = Some(i);
            }
        }
        if let Some(i) = remove {
            k.near.remove(i);
        }
        crate::widgets::form_menu_button(ui, theme::with_icon(Icon::Plus, tr!("Add")), |ui| {
            ui.set_width(260.0);
            let key = egui::Id::unique("keep away search").with(id);
            let mut query: String = ui.data(|d| d.get_temp(key)).unwrap_or_default();
            crate::widgets::search(ui, &mut query, tr!("Search blocks, terrains, layers"), 260.0).request_focus();
            ui.data_mut(|d| d.insert_temp(key, query.clone()));
            let q = query.trim().to_lowercase();
            let fits = |name: &str| q.is_empty() || name.to_lowercase().contains(&q);
            let mut picked: Option<Near> = None;
            let heading = |ui: &mut Ui, text: &str| {
                ui.add_space(4.0);
                ui.label(RichText::new(text).size(11.0).color(pal.weak));
            };
            egui::ScrollArea::vertical().id_salt((id, "keep away items")).max_height(320.0).auto_shrink([false, true]).show(ui, |ui| {
                heading(ui, tr!("Structures"));
                let taken = k.near.clone();
                let offer = |ui: &mut Ui, near: Near, name: String| -> Option<Near> {
                    if taken.contains(&near) || !fits(&name) {
                        return None;
                    }
                    ui.add(egui::Button::new(name).frame(false)).clicked().then_some(near)
                };
                let mut found: Vec<Option<Near>> = vec![offer(ui, Near::Structures, tr!("Any structure").to_owned())];
                for w in BLOCK_WORDS {
                    found.push(offer(ui, Near::Block(w.to_owned()), tr!("Any {word}", word = w)));
                }
                if !q.is_empty() && !q.contains(' ') && !BLOCK_WORDS.contains(&q.as_str()) {
                    let near = Near::Block(q.clone());
                    if !taken.contains(&near) && ui.add(egui::Button::new(tr!("Any block named “{word}”", word = q)).frame(false)).clicked() {
                        found.push(Some(near));
                    }
                }
                let blocks = blocks();
                if !blocks.is_empty() {
                    heading(ui, tr!("Blocks of the map's structures"));
                    for b in blocks.into_iter().take(200) {
                        let name = b.rsplit(':').next().unwrap_or(&b).replace('_', " ");
                        found.push(offer(ui, Near::Block(b), name));
                    }
                }
                if let Some(n) = found.into_iter().flatten().next() {
                    picked = Some(n);
                }
                heading(ui, tr!("On the map"));
                for item in crate::panels::filter_items(reg, None) {
                    if matches!(item.what, massif_core::filter::Match::Land) {
                        continue;
                    }
                    let near = Near::Column(item.what);
                    let name = crate::i18n::tr_name(&item.name).to_string();
                    if k.near.contains(&near) || !fits(&name) {
                        continue;
                    }
                    let clicked = ui
                        .horizontal(|ui| {
                            crate::inspect::swatch(ui, item.color);
                            let r = ui.add(egui::Button::new(&name).frame(false));
                            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| ui.label(RichText::new(item.kind).size(11.0).color(pal.weak)));
                            r.clicked()
                        })
                        .inner;
                    if clicked {
                        picked = Some(near);
                    }
                }
            });
            if let Some(n) = picked {
                k.near.push(n);
                ui.data_mut(|d| d.remove::<String>(key));
                ui.close();
            }
        });
    });
    let most = massif_core::keep_away::MAX_REACH;
    ui.horizontal_wrapped(|ui| {
        if toggle {
            ui.add_space(20.0);
        }
        let help = if nearby { tr!("In full within this distance: next to the water is 1 block from it.") } else { tr!("Nothing within this distance: next to a fence is 1 block from it.") };
        crate::widgets::drag(ui, egui::DragValue::new(&mut k.distance).range(0.0..=most).speed(0.2).max_decimals(1).suffix(tr!(" blocks"))).on_hover_text(help);
        ui.label(if nearby { tr!("around") } else { tr!("away") });
    });
    ui.horizontal_wrapped(|ui| {
        if toggle {
            ui.add_space(20.0);
        }
        crate::widgets::drag(ui, egui::DragValue::new(&mut k.soft).range(0.0..=most).speed(0.2).max_decimals(1).suffix(tr!(" blocks")))
            .on_hover_text(if nearby { tr!("Beyond the distance, the brush fades out over this many blocks (0: at once).") } else { tr!("Beyond the distance, the brush comes back in full over this many blocks (0: at once).") });
        ui.label(tr!("soft edge"));
    });
    if k.near.is_empty() {
        ui.add(egui::Label::new(RichText::new(if nearby { tr!("Add what to stay near") } else { tr!("Add what to keep away from") }).size(11.5).color(pal.weak)).wrap());
    }
}
