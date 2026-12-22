//! The species of trees as the interface lists them: one picker for the
//! Forest node's species, Populate's families and Grow trees, from the
//! open map's species (see `massif_core::species`).

use egui::{Context, Id, Ui};
use massif_core::species::{Recipe, Species};
use std::sync::Arc;

fn key() -> Id {
    Id::unique("massif map species")
}

/// Make the open map's own species those the pickers list (each frame:
/// kept only when they change).
pub fn publish(ctx: &Context, own: &[Species]) {
    let same = ctx.data(|d| d.get_temp::<Arc<Vec<Species>>>(key())).is_some_and(|had| had.as_slice() == own);
    if !same {
        ctx.data_mut(|d| d.insert_temp(key(), Arc::new(own.to_vec())));
    }
}

/// The open map's own species.
pub fn own(ctx: &Context) -> Arc<Vec<Species>> {
    ctx.data(|d| d.get_temp::<Arc<Vec<Species>>>(key())).unwrap_or_default()
}

/// Where a species is filed in the pickers.
pub fn family(s: &Species, own: &[Species]) -> &'static str {
    if own.iter().any(|o| o.id == s.id) {
        if massif_core::species::is_builtin(&s.id) { tn!("Edited for this map") } else { tn!("This map's") }
    } else {
        match s.recipe {
            Recipe::Grown(_) => tn!("Tree generator"),
            Recipe::Pack(_) => tn!("Tree pack"),
        }
    }
}

/// The name a species is shown by, `key` naming it (an id or an older
/// name): its own, else the key as it is, said not found.
pub fn label(ctx: &Context, key: &str) -> String {
    if key.trim().is_empty() || key.eq_ignore_ascii_case("none") {
        return tr!("None").to_owned();
    }
    match massif_core::species::find(&own(ctx), key) {
        // With the choices a graph makes for it: `Oak · Grand`.
        Some(s) => std::iter::once(crate::i18n::tr_name(&s.name)).chain(choices(key).iter().map(|c| crate::i18n::tr(c))).collect::<Vec<_>>().join(" · "),
        None => tr!("{key} (not in this map)", key),
    }
}

/// The choices `key` makes after its `@` (`oak@grand+detailed`), by their
/// names in Grow trees.
fn choices(key: &str) -> Vec<&'static str> {
    let Some((_, made)) = key.split_once('@') else { return Vec::new() };
    made.split('+')
        .filter_map(|c| match c.trim().to_ascii_lowercase().as_str() {
            "game" => Some("Game"),
            "grand" => Some("Grand"),
            "survival" => Some("Survival"),
            "detailed" => Some("Detailed"),
            c => massif_core::treegen::Form::ALL.into_iter().find(|f| f.id() == c).map(|f| f.name()),
        })
        .collect()
}

/// A picker of the map's species, `current` an id: gives the id picked.
/// `none` offers None (an empty id); `grown_only` lists only those the
/// tree generator grows (the ones Grow trees edits). Choices `current`
/// makes after an `@` (a graph's `oak@grand`) stay with the species
/// picked, until taken off.
pub fn picker(ui: &mut Ui, id: impl egui::AsIdSalt, current: &str, width: f32, none: bool, grown_only: bool) -> Option<String> {
    let own = own(ui.ctx());
    let every: Vec<Species> = massif_core::species::all(&own).into_iter().filter(|s| !grown_only || s.is_grown()).collect();
    let mut picked = None;
    let shown = label(ui.ctx(), current);
    crate::widgets::combo(Id::unique("species picker").with(id)).selected_text(shown).width(width).height(360.0).show_ui(ui, |ui| {
        if none && ui.selectable_label(current.trim().is_empty(), tr!("None")).clicked() {
            picked = Some(String::new());
        }
        if let Some((base, _)) = current.split_once('@')
            && ui.selectable_label(false, tr!("The species' own Scale and Blocks")).clicked()
        {
            picked = Some(base.to_owned());
        }
        let mut last = "";
        for s in &every {
            let f = family(s, &own);
            if f != last {
                ui.label(egui::RichText::new(crate::i18n::tr_name(f)).size(11.0).color(crate::theme::Palette::of(ui).weak));
                last = f;
            }
            let on = massif_core::species::find(&own, current).is_some_and(|c| c.id.split('@').next() == Some(s.id.as_str()));
            if ui.selectable_label(on, crate::i18n::tr_name(&s.name)).clicked() {
                picked = Some(match current.split_once('@') {
                    Some((_, made)) => format!("{}@{made}", s.id),
                    None => s.id.clone(),
                });
            }
        }
    });
    picked.filter(|p| p != current)
}
