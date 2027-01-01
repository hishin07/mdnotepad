//! View → Font: the font of the document's text in Edit, from a short list
//! of fonts that come with Windows.  Only the chosen one is read (the list
//! shows those that are installed); menus keep Segoe UI, and Raw its fixed
//! width font.

use std::{
    fs,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use eframe::egui::{self, FontFamily};

/// A font: its name and the files of its regular and bold faces.
struct Font {
    name: &'static str,
    /// Empty for the first one, the app's own.
    files: [&'static str; 2],
}

const FONTS: [Font; 9] = [
    Font {
        name: "Segoe UI",
        files: ["", ""],
    },
    Font {
        name: "Consolas",
        files: ["consola.ttf", "consolab.ttf"],
    },
    Font {
        name: "Calibri",
        files: ["calibri.ttf", "calibrib.ttf"],
    },
    Font {
        name: "Arial",
        files: ["arial.ttf", "arialbd.ttf"],
    },
    Font {
        name: "Verdana",
        files: ["verdana.ttf", "verdanab.ttf"],
    },
    Font {
        name: "Trebuchet MS",
        files: ["trebuc.ttf", "trebucbd.ttf"],
    },
    Font {
        name: "Georgia",
        files: ["georgia.ttf", "georgiab.ttf"],
    },
    Font {
        name: "Times New Roman",
        files: ["times.ttf", "timesbd.ttf"],
    },
    Font {
        name: "Courier New",
        files: ["cour.ttf", "courbd.ttf"],
    },
];

/// Index of the chosen font in [`FONTS`].
static CHOSEN: AtomicUsize = AtomicUsize::new(0);

pub(crate) fn family(bold: bool) -> FontFamily {
    FontFamily::Name(Arc::from(if bold { "document-bold" } else { "document" }))
}

/// The name of the chosen font.
pub(crate) fn chosen() -> &'static str {
    FONTS[CHOSEN.load(Ordering::Relaxed)].name
}

/// Choose the font named `name` (the app's own when there is none).
pub(crate) fn choose(name: &str) {
    let index = FONTS.iter().position(|font| font.name == name);
    CHOSEN.store(index.unwrap_or(0), Ordering::Relaxed);
}

/// The names of the fonts there are in `dir`, the app's own first.
pub(crate) fn installed(dir: Option<&Path>) -> Vec<&'static str> {
    FONTS
        .iter()
        .enumerate()
        .filter(|(index, font)| {
            *index == 0 || dir.is_some_and(|dir| dir.join(font.files[0]).is_file())
        })
        .map(|(_, font)| font.name)
        .collect()
}

/// Put the chosen font into `fonts` as the [`family`] pair, or take the
/// pair out when it is the app's own (or its file is gone).  Characters it
/// lacks come from the app's fonts.
pub(crate) fn define(fonts: &mut egui::FontDefinitions, dir: Option<&Path>) {
    for bold in [false, true] {
        fonts.families.remove(&family(bold));
        fonts.font_data.remove(data_name(bold));
    }
    let font = &FONTS[CHOSEN.load(Ordering::Relaxed)];
    let read = |file: &str| dir.and_then(|dir| fs::read(dir.join(file)).ok());
    if font.files[0].is_empty() {
        return;
    }
    let Some(regular) = read(font.files[0]) else {
        return;
    };
    let chain_of = |fonts: &egui::FontDefinitions, family: &FontFamily| {
        fonts.families.get(family).cloned().unwrap_or_default()
    };
    let plain = chain_of(fonts, &FontFamily::Proportional);
    let strong = chain_of(fonts, &crate::ui_style::bold_family());
    let has_bold = read(font.files[1]);
    let mut add = |bold: bool, data: Option<Vec<u8>>, rest: Vec<String>| {
        let mut chain = Vec::with_capacity(rest.len() + 1);
        if let Some(data) = data {
            let name = data_name(bold).to_owned();
            fonts
                .font_data
                .insert(name.clone(), Arc::new(egui::FontData::from_owned(data)));
            chain.push(name);
        }
        chain.extend(rest);
        fonts.families.insert(family(bold), chain);
    };
    add(false, Some(regular), plain);
    add(true, has_bold, strong);
}

const fn data_name(bold: bool) -> &'static str {
    if bold { "document-bold" } else { "document" }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chosen_font_comes_before_the_apps_own() {
        let dir = std::env::temp_dir().join(format!("mdnotepad-fonts-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let data = include_bytes!("../../../assets/fonts/SourceCodePro-Regular.ttf");
        let _ = fs::write(dir.join("consola.ttf"), data);
        assert_eq!(installed(Some(&dir)), ["Segoe UI", "Consolas"]);
        assert_eq!(installed(None), ["Segoe UI"]);

        let mut fonts = crate::ui_style::font_definitions(None, None);
        choose("Consolas");
        define(&mut fonts, Some(&dir));
        let first = |fonts: &egui::FontDefinitions, bold| {
            fonts
                .families
                .get(&family(bold))
                .and_then(|chain| chain.first().cloned())
        };
        assert_eq!(first(&fonts, false).as_deref(), Some("document"));
        // No bold file here: the app's own bold.
        assert!(first(&fonts, true).is_some_and(|name| name != "document-bold"));
        // Laid out with it.
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts.clone());
        let mut width = 0.0;
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            let font = egui::FontId::new(20.0, family(false));
            width = ctx.fonts_mut(|fonts| fonts.glyph_width(&font, 'i'));
        });
        assert!(width > 8.0, "fixed width: {width}");

        choose("Not a font");
        assert_eq!(chosen(), "Segoe UI");
        define(&mut fonts, Some(&dir));
        assert_eq!(first(&fonts, false), None);
        let _ = fs::remove_dir_all(&dir);
    }
}
