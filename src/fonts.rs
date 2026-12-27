use ab_glyph::{Font, FontRef};
use eframe::egui::{Context, FontData, FontDefinitions};
use std::path::PathBuf;

#[cfg(target_os = "linux")]
fn candidates() -> impl Iterator<Item = (PathBuf, u32, char)> {
    [
        ("DejaVu Sans Mono:charset=2500", '─'),
        ("Noto Sans Symbols 2:charset=2714", '✔'),
        ("Symbols Nerd Font Mono:charset=e0b0 f120", '\u{f120}'),
        ("monospace:charset=4e2d:lang=zh-cn", '中'),
    ]
    .into_iter()
    .filter_map(|(pattern, sample)| {
        let output = std::process::Command::new("fc-match")
            .args(["-f", "%{file}\n%{index}", pattern])
            .output()
            .ok()?;
        let (path, index) = std::str::from_utf8(&output.stdout)
            .ok()?
            .rsplit_once('\n')?;
        Some((path.into(), index.parse().ok()?, sample))
    })
}

#[cfg(not(target_os = "linux"))]
fn candidates() -> impl Iterator<Item = (PathBuf, u32, char)> {
    [
        ("/System/Library/Fonts/Menlo.ttc", '─'),
        ("/System/Library/Fonts/Apple Symbols.ttf", '→'),
        ("/System/Library/Fonts/PingFang.ttc", '中'),
        ("/System/Library/Fonts/STHeiti Light.ttc", '中'),
    ]
    .into_iter()
    .map(|(path, sample)| (path.into(), 0, sample))
}

fn add_fallback(defs: &mut FontDefinitions, path: PathBuf, index: u32, sample: char) {
    let name = format!("{}#{index}", path.display());
    if defs.font_data.contains_key(&name) {
        return;
    }
    let Ok(bytes) = std::fs::read(path) else {
        return;
    };
    // egui panics on invalid fonts, including invalid collection indices.
    let Ok(font) = FontRef::try_from_slice_and_index(&bytes, index) else {
        return;
    };
    // Fontconfig can return an unrelated face when a requested font is absent.
    if font.glyph_id(sample).0 == 0 {
        return;
    }
    let mut data = FontData::from_owned(bytes);
    data.index = index;
    defs.font_data.insert(name.clone(), data.into());
    for family in defs.families.values_mut() {
        family.push(name.clone());
    }
}

pub(crate) fn install(ctx: &Context) {
    let mut defs = FontDefinitions::default();
    for (path, index, sample) in candidates() {
        add_fallback(&mut defs, path, index, sample);
    }
    ctx.set_fonts(defs);
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Color32, FontId};

    #[test]
    #[ignore = "requires installed Chinese and symbol fonts"]
    fn renders_chinese_and_symbols() {
        let ctx = Context::default();
        install(&ctx);
        let _ = ctx.run(Default::default(), |ctx| {
            ctx.fonts(|fonts| {
                let id = FontId::monospace(16.);
                for c in "中文漢字，。─│✓→⣿".chars() {
                    assert!(fonts.has_glyph(&id, c), "missing {c}");
                    let galley = fonts.layout_no_wrap(c.to_string(), id.clone(), Color32::WHITE);
                    assert!(
                        !galley.rows[0].visuals.mesh.vertices.is_empty(),
                        "blank {c}"
                    );
                }
            });
        });
    }
}
