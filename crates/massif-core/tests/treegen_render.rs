//! Pictures of the tree generator's presets beside the tree pack's trees:
//! `TREEGEN_RENDER_DIR=<dir> cargo test -p massif-core --test treegen_render -- --nocapture`.

use massif_core::objects::ObjectDef;
use massif_core::treegen::{TreePreset, grow};
use massif_core::treepack::TreeKind;

/// The object seen from a corner, each block four pixels wide, as the
/// app's object pictures are.
fn picture(def: &ObjectDef) -> image::RgbaImage {
    let [w, h, l] = def.size.map(|s| s as usize);
    let (iw, ih) = ((w + l) * 2 + 2, w + l + 2 * h + 2);
    let mut img = image::RgbaImage::from_pixel(iw as u32, ih as u32, image::Rgba([235, 235, 232, 255]));
    for d in 0..w + l {
        for y in 0..h {
            for x in d.saturating_sub(l - 1)..=d.min(w - 1) {
                let z = d - x;
                let k = def.at(x, y, z);
                if k == 0 {
                    continue;
                }
                let c = def.color(k);
                let sx = (x + l - 1 - z) * 2;
                let sy = x + z + 2 * (h - 1 - y);
                for (dx, dy, f) in [(0, 0, 1.12), (1, 0, 1.12), (2, 0, 1.12), (3, 0, 1.12), (0, 1, 1.12), (1, 1, 1.12), (2, 1, 1.12), (3, 1, 1.12), (0, 2, 0.82), (1, 2, 0.82), (2, 2, 0.64), (3, 2, 0.64), (0, 3, 0.82), (1, 3, 0.82), (2, 3, 0.64), (3, 3, 0.64)] {
                    let (px, py) = ((sx + dx) as u32, (sy + dy) as u32);
                    if px < img.width() && py < img.height() {
                        let s = |v: u8| (v as f32 * f).min(255.0) as u8;
                        img.put_pixel(px, py, image::Rgba([s(c[0]), s(c[1]), s(c[2]), 255]));
                    }
                }
            }
        }
    }
    img
}

/// Pictures in a row on a light ground, scaled up.
fn row(defs: &[ObjectDef], scale: u32) -> image::RgbaImage {
    let pics: Vec<_> = defs.iter().map(picture).collect();
    let w: u32 = pics.iter().map(|p| p.width() + 8).sum();
    let h = pics.iter().map(|p| p.height()).max().unwrap_or(1);
    let mut out = image::RgbaImage::from_pixel(w, h, image::Rgba([235, 235, 232, 255]));
    let mut x = 0;
    for p in &pics {
        image::imageops::overlay(&mut out, p, x as i64, (h - p.height()) as i64);
        x += p.width() + 8;
    }
    image::imageops::resize(&out, w * scale, h * scale, image::imageops::FilterType::Nearest)
}

#[test]
fn render_presets() {
    let Ok(dir) = std::env::var("TREEGEN_RENDER_DIR") else { return };
    std::fs::create_dir_all(&dir).unwrap();
    let pack = |k: TreeKind| k.trees().into_iter().take(3).collect::<Vec<_>>();
    let pairs = [
        (TreePreset::Oak, TreeKind::BigOak),
        (TreePreset::Spruce, TreeKind::TallSpruce),
        (TreePreset::Birch, TreeKind::Birch),
        (TreePreset::Cherry, TreeKind::Cherry),
        (TreePreset::Palm, TreeKind::Palm),
        (TreePreset::Willow, TreeKind::Willow),
        (TreePreset::Acacia, TreeKind::Acacia),
        (TreePreset::Dead, TreeKind::Dead),
        (TreePreset::GiantSequoia, TreeKind::Redwood),
        (TreePreset::GreatOak, TreeKind::BigOak),
    ];
    let mut rows = Vec::new();
    for (preset, kind) in pairs {
        let mut grown = Vec::new();
        for seed in 1..4 {
            let mut p = preset.params();
            p.seed = seed;
            p.survival = false;
            grown.push(grow(&p, preset.name()));
        }
        let mut p = preset.params();
        p.survival = true;
        grown.push(grow(&p, "s"));
        let (a, b) = (row(&pack(kind), 1), row(&grown, 1));
        let mut both = image::RgbaImage::from_pixel(a.width() + 40 + b.width(), a.height().max(b.height()), image::Rgba([235, 235, 232, 255]));
        let bh = both.height();
        image::imageops::overlay(&mut both, &a, 0, (bh - a.height()) as i64);
        // A rule between the pack's trees and the grown ones.
        for y in 0..both.height() {
            both.put_pixel(a.width() + 19, y, image::Rgba([160, 160, 160, 255]));
        }
        image::imageops::overlay(&mut both, &b, (a.width() + 40) as i64, (bh - b.height()) as i64);
        let name = preset.name().to_lowercase().replace(' ', "-");
        image::imageops::resize(&both, both.width() * 3, both.height() * 3, image::imageops::FilterType::Nearest).save(format!("{dir}/{name}.png")).unwrap();
        println!("{name}: {:?}, {} block states", grown[0].size, grown[0].palette.len());
        rows.push(both);
    }
    let w = rows.iter().map(|r| r.width()).max().unwrap();
    let h: u32 = rows.iter().map(|r| r.height() + 10).sum();
    let mut sheet = image::RgbaImage::from_pixel(w, h, image::Rgba([235, 235, 232, 255]));
    let mut y = 0;
    for r in &rows {
        image::imageops::overlay(&mut sheet, r, 0, y as i64);
        y += r.height() + 10;
    }
    image::imageops::resize(&sheet, w * 2, h * 2, image::imageops::FilterType::Nearest).save(format!("{dir}/all.png")).unwrap();
    // Giants beside an oak, at the same scale.
    let scale: Vec<_> = [TreePreset::Oak, TreePreset::GreatOak, TreePreset::GiantSequoia, TreePreset::Spruce].iter().map(|p| grow(&p.params(), p.name())).collect();
    row(&scale, 2).save(format!("{dir}/scale.png")).unwrap();
}

/// The feet of the presets' trees, close up, on a layer of grass:
/// `TREEGEN_RENDER_DIR=<dir> cargo test -p massif-core --test treegen_render feet -- --nocapture`.
#[test]
fn render_feet() {
    let Ok(dir) = std::env::var("TREEGEN_RENDER_DIR") else { return };
    std::fs::create_dir_all(&dir).unwrap();
    let mut rows = Vec::new();
    for preset in TreePreset::ALL {
        let mut feet = Vec::new();
        for seed in 1..5 {
            let mut p = preset.params();
            p.seed = seed;
            let def = grow(&p, preset.name());
            // The ground's top layer and the six layers over it, nine blocks
            // round the trunk (fourteen for the giants).
            let n = if p.trunk > 4.0 { 14 } else { 9 };
            let [ax, ay, az] = def.anchor.map(|a| a as i32);
            let (side, h) = (2 * n + 1, 8);
            let mut palette = def.palette.clone();
            palette.push("minecraft:grass_block[snowy=false]".to_owned());
            let grass = (palette.len() - 1) as u16;
            let mut data = vec![0u16; (side * side * h) as usize];
            for y in 0..h {
                for z in 0..side {
                    for x in 0..side {
                        let (sx, sy, sz) = (ax - n + x, ay - 1 + y, az - n + z);
                        let inside = (0..def.size[0] as i32).contains(&sx) && (0..def.size[1] as i32).contains(&sy) && (0..def.size[2] as i32).contains(&sz);
                        let k = if inside { def.at(sx as usize, sy as usize, sz as usize) } else { 0 };
                        data[(x + z * side + y * side * side) as usize] = if k == 0 && y == 0 { grass } else { k };
                    }
                }
            }
            feet.push(ObjectDef::new(preset.name(), [side as u16, h as u16, side as u16], palette, data));
        }
        rows.push(row(&feet, 1));
    }
    let w = rows.iter().map(|r| r.width()).max().unwrap();
    let h: u32 = rows.iter().map(|r| r.height() + 10).sum();
    let mut sheet = image::RgbaImage::from_pixel(w, h, image::Rgba([235, 235, 232, 255]));
    let mut y = 0;
    for r in &rows {
        image::imageops::overlay(&mut sheet, r, 0, y as i64);
        y += r.height() + 10;
    }
    image::imageops::resize(&sheet, w * 3, h * 3, image::imageops::FilterType::Nearest).save(format!("{dir}/feet.png")).unwrap();
}

/// A player's height beside the trees: two red blocks.
fn player() -> ObjectDef {
    ObjectDef::new("player", [1, 2, 1], vec!["minecraft:air".into(), "minecraft:red_concrete".into()], vec![1, 1])
}

/// Each preset at the game's sizes (four seeds) beside its grand tree, a
/// player's height between them:
/// `TREEGEN_RENDER_DIR=<dir> cargo test -p massif-core --test treegen_render scales -- --nocapture`.
#[test]
fn render_scales() {
    use massif_core::treegen::TreeScale;
    let Ok(dir) = std::env::var("TREEGEN_RENDER_DIR") else { return };
    std::fs::create_dir_all(&dir).unwrap();
    let mut rows = Vec::new();
    for preset in TreePreset::ALL {
        let mut defs = vec![player()];
        for seed in 1..5 {
            let mut p = preset.params_at(TreeScale::Game);
            p.seed = seed;
            let d = grow(&p, preset.name());
            println!("{} game seed {seed}: {:?}", preset.name(), d.size);
            defs.push(d);
        }
        defs.push(player());
        defs.push(grow(&preset.params_at(TreeScale::Grand), preset.name()));
        let r = row(&defs, 2);
        r.save(format!("{dir}/scale-{}.png", preset.name().to_lowercase().replace(' ', "-"))).unwrap();
        rows.push(r);
    }
    let w = rows.iter().map(|r| r.width()).max().unwrap();
    let h: u32 = rows.iter().map(|r| r.height() + 10).sum();
    let mut sheet = image::RgbaImage::from_pixel(w, h, image::Rgba([235, 235, 232, 255]));
    let mut y = 0;
    for r in &rows {
        image::imageops::overlay(&mut sheet, r, 0, y as i64);
        y += r.height() + 10;
    }
    sheet.save(format!("{dir}/scales.png")).unwrap();
}

/// Only the game-size trees, larger, with the player: to judge their shape.
#[test]
fn render_game() {
    use massif_core::treegen::TreeScale;
    let Ok(dir) = std::env::var("TREEGEN_RENDER_DIR") else { return };
    std::fs::create_dir_all(&dir).unwrap();
    let mut defs = vec![player()];
    for preset in TreePreset::ALL {
        let mut p = preset.params_at(TreeScale::Game);
        p.seed = 2;
        defs.push(grow(&p, preset.name()));
    }
    row(&defs, 4).save(format!("{dir}/game.png")).unwrap();
}

/// The object seen from the side, the nearest block of each column, each
/// block `px` pixels, its anchor's layer on a grass line.
fn side(def: &ObjectDef, px: u32) -> image::RgbaImage {
    let [w, h, l] = def.size.map(|s| s as usize);
    let mut img = image::RgbaImage::from_pixel(w as u32 * px, h as u32 * px, image::Rgba([235, 235, 232, 255]));
    for y in 0..h {
        for x in 0..w {
            if let Some((z, k)) = (0..l).map(|z| (z, def.at(x, y, z))).find(|&(_, k)| k != 0) {
                let c = def.color(k);
                let f = 1.0 - 0.35 * z as f32 / l.max(1) as f32;
                let s = |v: u8| (v as f32 * f) as u8;
                for dy in 0..px {
                    for dx in 0..px {
                        let edge = dx == 0 || dy == 0;
                        let g = if edge { 0.85 } else { 1.0 };
                        img.put_pixel(x as u32 * px + dx, (h - 1 - y) as u32 * px + dy, image::Rgba([(s(c[0]) as f32 * g) as u8, (s(c[1]) as f32 * g) as u8, (s(c[2]) as f32 * g) as u8, 255]));
                    }
                }
            }
        }
    }
    img
}

/// Side views in a row, standing on one line at their anchors, a player's
/// two blocks first, with a line every five blocks of height.
fn side_row(defs: &[ObjectDef], px: u32) -> image::RgbaImage {
    let pics: Vec<_> = defs.iter().map(|d| (side(d, px), d.anchor[1] as u32)).collect();
    let above = pics.iter().map(|(p, a)| p.height() / px - a).max().unwrap_or(1) + 1;
    let below = pics.iter().map(|(_, a)| *a).max().unwrap_or(0);
    let w: u32 = pics.iter().map(|(p, _)| p.width() + 2 * px).sum::<u32>() + 2 * px;
    let h = (above + below) * px;
    let mut out = image::RgbaImage::from_pixel(w, h, image::Rgba([235, 235, 232, 255]));
    for k in (0..above).step_by(5) {
        let y = (above - k) * px;
        for x in 0..w {
            out.put_pixel(x, y.min(h - 1), image::Rgba([200, 200, 196, 255]));
        }
    }
    let mut x = px;
    for (p, a) in &pics {
        let top = (above - (p.height() / px - a)) * px;
        image::imageops::overlay(&mut out, p, x as i64, top as i64);
        x += p.width() + 2 * px;
    }
    out
}

/// Every preset from the side at the game's sizes, then at grand ones,
/// a player's height first:
/// `TREEGEN_RENDER_DIR=<dir> cargo test -p massif-core --test treegen_render sides -- --nocapture`.
#[test]
fn render_sides() {
    use massif_core::treegen::TreeScale;
    let Ok(dir) = std::env::var("TREEGEN_RENDER_DIR") else { return };
    std::fs::create_dir_all(&dir).unwrap();
    let mut game = vec![player()];
    for preset in TreePreset::ALL {
        for seed in 1..3 {
            let mut p = preset.params_at(TreeScale::Game);
            p.seed = seed;
            game.push(grow(&p, preset.name()));
        }
    }
    side_row(&game, 6).save(format!("{dir}/sides-game.png")).unwrap();
    for preset in TreePreset::ALL {
        let mut defs = vec![player()];
        for seed in 1..5 {
            let mut p = preset.params_at(TreeScale::Game);
            p.seed = seed;
            defs.push(grow(&p, preset.name()));
        }
        side_row(&defs, 10).save(format!("{dir}/side-{}.png", preset.name().to_lowercase().replace(' ', "-"))).unwrap();
    }
    let mut grand = vec![player()];
    grand.extend(TreePreset::ALL.iter().filter(|p| !matches!(p, TreePreset::GiantSequoia | TreePreset::GreatOak)).map(|p| grow(&p.params(), p.name())));
    side_row(&grand, 3).save(format!("{dir}/sides-grand.png")).unwrap();
}

/// The families at the game's sizes, each alive, dead, fallen and a stump,
/// then bent by the wind, in Detailed:
/// `TREEGEN_RENDER_DIR=<dir> cargo test -p massif-core --test treegen_render families -- --nocapture`.
#[test]
fn render_families() {
    use massif_core::treegen::{Form, TreeScale};
    let Ok(dir) = std::env::var("TREEGEN_RENDER_DIR") else { return };
    std::fs::create_dir_all(&dir).unwrap();
    let sheet = |rows: Vec<image::RgbaImage>, file: &str| {
        let w = rows.iter().map(|r| r.width()).max().unwrap();
        let h: u32 = rows.iter().map(|r| r.height() + 10).sum();
        let mut out = image::RgbaImage::from_pixel(w, h, image::Rgba([235, 235, 232, 255]));
        let mut y = 0;
        for r in &rows {
            image::imageops::overlay(&mut out, r, 0, y as i64);
            y += r.height() + 10;
        }
        out.save(format!("{dir}/{file}")).unwrap();
    };
    for scale in TreeScale::ALL {
        let mut rows = Vec::new();
        for preset in TreePreset::ALL {
            if preset == TreePreset::GiantSequoia && scale == TreeScale::Grand {
                continue;
            }
            let mut trees = Vec::new();
            for seed in 1..3 {
                for form in Form::ALL {
                    let mut p = preset.params_at(scale);
                    p.seed = seed;
                    p.survival = false;
                    p.form = form;
                    p.moss = if form == Form::Alive { 0.0 } else { 0.7 };
                    trees.push(grow(&p, preset.name()));
                }
            }
            rows.push(row(&trees, 3));
        }
        sheet(rows, &format!("families-{}.png", scale.id()));
    }
    // The wind, from calm to strong, and thin rims.
    let mut rows = Vec::new();
    for preset in [TreePreset::Oak, TreePreset::Pine, TreePreset::Spruce, TreePreset::Birch, TreePreset::Beech] {
        let trees: Vec<_> = [0.0, 0.3, 0.6, 1.0]
            .iter()
            .map(|&lean| {
                let mut p = preset.params_at(TreeScale::Grand);
                p.survival = false;
                p.lean = lean;
                p.edge = 0.6;
                grow(&p, "t")
            })
            .collect();
        rows.push(row(&trees, 2));
    }
    sheet(rows, "wind.png");
}
