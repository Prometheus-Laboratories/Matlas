//! Grow trees: the dialog opened from the object layers, its picture of
//! the tree, and the trees added to a new layer and to the one picked.
//! With MASSIF_SNAPSHOT_DIR, renders of the dialog for a few kinds.

use super::tests::harness_with;
use super::*;
use egui_kittest::kittest::Queryable;

fn ppp() -> f32 {
    std::env::var("MASSIF_SNAPSHOT_PPP").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0)
}

#[test]
fn grown_trees_go_to_a_new_layer_and_to_the_one_picked() {
    let mut h = harness_with(ThemeChoice::Dark, ppp());
    h.run_steps(3);
    let layers = h.state().doc.world.registry.object_layers.len();
    let objects = h.state().doc.world.registry.objects.len();
    h.state_mut().tools.grow_trees = true;
    h.run_steps(5);
    assert!(matches!(h.state().dialog, Some(Dialog::GrowTrees(_))), "the dialog opens");
    if let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from) {
        let _ = std::fs::create_dir_all(&dir);
        for name in ["oak", "willow", "palm"] {
            if let Some(Dialog::GrowTrees(f)) = &mut h.state_mut().dialog {
                f.pick(&massif_core::species::find(&[], name).unwrap());
            }
            h.run_steps(4);
            h.render().expect("rendered").save(dir.join(format!("grow-trees-{name}@{}x.png", ppp()))).unwrap();
        }
    }
    // The dialog fades in before it takes clicks.
    h.run_steps(20);
    h.get_by_label_contains("to a new layer").click();
    h.run_steps(4);
    assert!(h.state().dialog.is_none(), "closed once added");
    let reg = &h.state().doc.world.registry;
    assert_eq!(reg.object_layers.len(), layers + 1, "a new layer");
    // Six trees and six smaller ones for Tree sizes.
    assert_eq!(reg.objects.len(), objects + 12);
    let layer = reg.object_layers.last().unwrap();
    assert_eq!(layer.objects.iter().filter(|o| o.1 > 0).count(), 6);
    assert!(reg.objects[objects..].iter().all(|o| o.source == massif_core::treegen::SOURCE));
    assert!(reg.objects[objects..].iter().all(|o| o.origin.is_some()), "trees of a species");
    assert_eq!(h.state().tools.object_layer as usize, reg.object_layers.len(), "the new layer is picked");
    // Again, into the layer picked.
    h.state_mut().tools.grow_trees = true;
    h.run_steps(20);
    h.get_by_label_contains("Add to ").click();
    h.run_steps(4);
    let reg = &h.state().doc.world.registry;
    assert_eq!(reg.object_layers.len(), layers + 1, "no other layer");
    assert_eq!(reg.object_layers.last().unwrap().objects.len(), 24);
    // Drooping oaks, saved as the species: every oak of the map grows
    // again, and the map keeps the species.
    let oaks: Vec<usize> = reg.objects.iter().enumerate().filter(|(_, o)| o.origin.as_ref().is_some_and(|g| g.species == "oak")).map(|(k, _)| k).collect();
    let before: Vec<Vec<u16>> = oaks.iter().map(|&k| reg.objects[k].blocks.clone()).collect();
    h.state_mut().tools.grow_trees = true;
    h.run_steps(20);
    if let Some(Dialog::GrowTrees(f)) = &mut h.state_mut().dialog {
        f.pick(&massif_core::species::find(&[], "oak").unwrap());
        f.params.gravity = 0.95;
        f.params.height += 4.0;
    }
    h.run_steps(4);
    h.get_by_label("Save species").click();
    h.run_steps(4);
    let reg = &h.state().doc.world.registry;
    assert_eq!(reg.species.len(), 1, "the edited oak, kept in the map");
    assert_eq!(massif_core::species::find(&reg.species, "Oak").unwrap().recipe, massif_core::species::Recipe::Grown(reg.species[0].recipe.clone().grown().unwrap()));
    let after: Vec<Vec<u16>> = oaks.iter().map(|&k| reg.objects[k].blocks.clone()).collect();
    assert!(!oaks.is_empty() && before.iter().zip(&after).all(|(a, b)| a != b), "every oak grown again");
    if let Some(Dialog::GrowTrees(f)) = &h.state().dialog {
        assert!(f.said.as_deref().is_some_and(|s| s.contains(&oaks.len().to_string())), "{:?}", f.said);
    }
}

/// Scale and Blocks, two segmented controls under the species: Grand takes
/// the preset's grand settings, Detailed its branches of fences; rendered
/// light and dark with MASSIF_SNAPSHOT_DIR.
#[test]
fn scale_and_blocks_are_two_choices_of_the_species() {
    use massif_core::treegen::{TreePreset, TreeScale};
    for theme in [ThemeChoice::Light, ThemeChoice::Dark] {
        let mut h = harness_with(theme, ppp());
        h.run_steps(3);
        h.state_mut().tools.grow_trees = true;
        h.run_steps(20);
        let params = |h: &egui_kittest::Harness<'_, crate::app::MassifApp>| match &h.state().dialog {
            Some(Dialog::GrowTrees(f)) => f.params.clone(),
            _ => panic!("the dialog is open"),
        };
        let p = params(&h);
        assert_eq!((p.scale, p.survival, p.height), (TreeScale::Game, true, TreePreset::Oak.params_at(TreeScale::Game).height));
        if let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from) {
            let _ = std::fs::create_dir_all(&dir);
            h.render().expect("rendered").save(dir.join(format!("grow-trees-game-{theme:?}@{}x.png", ppp()))).unwrap();
        }
        h.get_by_label("Grand").click();
        h.run_steps(4);
        h.get_by_label("Detailed").click();
        h.run_steps(4);
        let p = params(&h);
        assert_eq!((p.scale, p.survival, p.height), (TreeScale::Grand, false, TreePreset::Oak.params().height));
        if let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from) {
            h.render().expect("rendered").save(dir.join(format!("grow-trees-grand-{theme:?}@{}x.png", ppp()))).unwrap();
        }
        h.get_by_label("Game").click();
        h.run_steps(4);
        let p = params(&h);
        assert_eq!((p.scale, p.survival), (TreeScale::Game, false));
    }
}

/// Block set, Engine and Form: Conquest Reforged lays the mod's blocks and
/// offers its woods and leaves, Growth and a form are kept in the species'
/// settings; rendered with MASSIF_SNAPSHOT_DIR.
#[test]
fn conquest_growth_and_forms_are_choices_of_the_species() {
    use massif_core::treegen::{Engine, Form};
    let mut h = harness_with(ThemeChoice::Dark, ppp());
    // The game's blocks and the mod's, where they are (MASSIF_CONQUEST_JAR):
    // the trees with their textures.
    if let Some((vanilla, modded)) = crate::gradient_ui::shots::catalogues() {
        h.state_mut().blocks.catalogue = Some(std::sync::Arc::new(modded.unwrap_or(vanilla)));
    }
    h.run_steps(3);
    h.state_mut().tools.grow_trees = true;
    h.run_steps(20);
    let params = |h: &egui_kittest::Harness<'_, crate::app::MassifApp>| match &h.state().dialog {
        Some(Dialog::GrowTrees(f)) => f.params.clone(),
        _ => panic!("the dialog is open"),
    };
    let shot = |h: &mut egui_kittest::Harness<'_, crate::app::MassifApp>, name: &str| {
        if let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from) {
            let _ = std::fs::create_dir_all(&dir);
            h.render().expect("rendered").save(dir.join(format!("grow-trees-{name}@{}x.png", ppp()))).unwrap();
        }
    };
    let shown = |h: &egui_kittest::Harness<'_, crate::app::MassifApp>| match &h.state().dialog {
        Some(Dialog::GrowTrees(f)) => f.shown,
        _ => panic!("the dialog is open"),
    };
    // The tree as it grows first.
    assert_eq!(shown(&h), crate::grow_trees::Shown::Procedural);
    shot(&mut h, "procedural");
    h.get_by_label("Grand").click();
    h.run_steps(4);
    if !crate::grow_trees::conquest_loaded(h.state().blocks.catalogue.as_deref()) {
        // Without the mod's blocks, Conquest Reforged is offered neither as
        // a set nor as a view of the tree; the rest is the same.
        h.get_by_label("Conquest Reforged").click();
        h.run_steps(4);
        assert!(params(&h).block_set.is_none(), "Conquest Reforged is not offered without the mod's blocks");
        assert!(h.query_by_label("Conquest").is_none(), "nor its blocks as a view");
        // (Growth grows in the mod's blocks only, for now.)
        assert!(h.query_by_label("Growth").is_none(), "Growth is not offered in the game's blocks");
        h.get_by_label("Dead").click();
        h.run_steps(4);
        let p = params(&h);
        assert_eq!((p.engine, p.form), (Engine::Rules, Form::Dead));
        return;
    }
    h.get_by_label("Conquest Reforged").click();
    h.run_steps(4);
    h.get_by_label("Growth").click();
    h.run_steps(4);
    let p = params(&h);
    assert_eq!(p.block_set.as_ref().map(|s| s.id.as_str()), Some("conquest_trees"));
    assert_eq!((p.engine, p.form, p.wood.as_str()), (Engine::Growth, Form::Alive, "oak"));
    if let Some(Dialog::GrowTrees(f)) = &mut h.state_mut().dialog {
        f.params.leaves = "conquest:beech_tree_leaves".into();
    }
    h.run_steps(20);
    shot(&mut h, "procedural-grand");
    // Its blocks, the mod's then the game's: the setting stays.
    h.get_by_label("Conquest").click();
    h.run_steps(20);
    assert_eq!(shown(&h), crate::grow_trees::Shown::Conquest);
    shot(&mut h, "conquest");
    h.get_all_by_label("Minecraft").last().expect("the picture's Minecraft").click();
    h.run_steps(20);
    assert_eq!(shown(&h), crate::grow_trees::Shown::Minecraft);
    assert!(params(&h).block_set.is_some(), "the picture's blocks leave the species' set alone");
    shot(&mut h, "minecraft");
    h.get_by_label("Conquest").click();
    h.get_by_label("Dead").click();
    h.run_steps(20);
    assert_eq!(params(&h).form, Form::Dead);
    shot(&mut h, "conquest-dead");
    // The game's set: the blocks shown follow.
    h.get_all_by_label("Minecraft").next().expect("the set's Minecraft").click();
    h.run_steps(4);
    assert_eq!(shown(&h), crate::grow_trees::Shown::Minecraft);
    let p = params(&h);
    assert!(p.block_set.is_none() && p.leaves == "oak", "back to the game's blocks and leaves");
    assert_eq!(p.engine, Engine::Rules, "the game's blocks grow by Rules");
}
