//! The generator's trees in the game's blocks stay the same, block for
//! block: every preset at both scales, Survival and Detailed, over a few
//! seeds and woods, against fingerprints taken before the generator laid
//! roles rather than blocks. Maps saved before grow the trees they had.
//! `MASSIF_BLESS=1` writes the fingerprints anew (only for a change meant
//! to alter the trees).

use massif_core::objects::ObjectDef;
use massif_core::treegen::{TreePreset, TreeScale, grow};

/// FNV-1a over the box, the anchor and every block's state.
fn fingerprint(def: &ObjectDef) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |bytes: &[u8]| {
        for &b in bytes {
            h ^= b as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    };
    for s in def.size.iter().chain(def.anchor.iter()) {
        eat(&s.to_le_bytes());
    }
    for &k in &def.blocks {
        eat(def.palette[k as usize].as_bytes());
        eat(b";");
    }
    h
}

fn cases() -> Vec<(String, u64)> {
    let mut out = Vec::new();
    for preset in TreePreset::BEFORE_1_5_2 {
        for scale in TreeScale::ALL {
            for survival in [true, false] {
                let seeds = if scale == TreeScale::Grand && matches!(preset, TreePreset::GiantSequoia | TreePreset::GreatOak) { 1 } else { 4 };
                for seed in 0..seeds {
                    let mut p = preset.params_at(scale);
                    p.seed = seed;
                    p.survival = survival;
                    let name = format!("{} {} {} {seed}", preset.name(), scale.name(), if survival { "survival" } else { "detailed" });
                    out.push((name, fingerprint(&grow(&p, "t"))));
                }
            }
        }
    }
    // Other woods and leaves: the trims, walls, stems and mixes.
    for (wood, leaves) in [("birch", "birch"), ("crimson", "warped_wart_block"), ("mangrove", "mangrove"), ("pale_oak", "pale_oak"), ("acacia", "azalea"), ("cherry", "cherry"), ("dark_oak", "oak"), ("jungle", "jungle")] {
        for survival in [true, false] {
            let mut p = TreePreset::Oak.params_at(TreeScale::Grand);
            p.wood = wood.into();
            p.leaves = leaves.into();
            p.survival = survival;
            p.seed = 7;
            out.push((format!("Oak {wood}/{leaves} {}", if survival { "survival" } else { "detailed" }), fingerprint(&grow(&p, "t"))));
        }
    }
    out
}

#[test]
fn vanilla_trees_are_the_same_block_for_block() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/treegen_fingerprints.txt");
    let now = cases();
    let text: String = now.iter().map(|(n, h)| format!("{n}\t{h:016x}\n")).collect();
    if std::env::var("MASSIF_BLESS").is_ok() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        return;
    }
    let before = std::fs::read_to_string(&path).expect("tests/data/treegen_fingerprints.txt");
    let wrong: Vec<String> = before.lines().zip(text.lines()).filter(|(a, b)| a != b).map(|(a, b)| format!("{a}  →  {b}")).collect();
    assert_eq!(before.lines().count(), text.lines().count());
    assert!(wrong.is_empty(), "{} of {} trees changed:\n{}", wrong.len(), now.len(), wrong.join("\n"));
}
