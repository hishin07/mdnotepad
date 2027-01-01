//! Following links from the editor: Ctrl+click or the right-click menu.
//! A link goes to a web page (in the browser), to a section of the document
//! (`#title`), or to another text file next to it.

use crate::lang::{tr, trf};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use eframe::egui;

use crate::{
    RustdownApp,
    edit_ops::{byte_to_char, char_to_byte},
    live_format::{Analysis, SpanKind},
    nav::{outline, panel::NavScrollTarget},
};

/// How long the pointer rests on a link before its address shows.
const HINT_DELAY: f32 = 0.5;

/// What opening a link's address does.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Target {
    /// In the browser or mail program.
    Web(String),
    /// A section of this document (its `#` name).
    Section(String),
    /// Another file, and the section in it.
    File(String, Option<String>),
}

fn starts_with_ignoring_case(text: &str, start: &str) -> bool {
    text.get(..start.len())
        .is_some_and(|begin| begin.eq_ignore_ascii_case(start))
}

impl Target {
    fn of(address: &str) -> Option<Self> {
        let address = address.trim();
        if let Some(name) = address.strip_prefix('#') {
            return Some(Self::Section(decoded(name)));
        }
        if ["http://", "https://", "mailto:"]
            .iter()
            .any(|scheme| starts_with_ignoring_case(address, scheme))
        {
            return Some(Self::Web(address.to_owned()));
        }
        if starts_with_ignoring_case(address, "www.") {
            return Some(Self::Web(format!("https://{address}")));
        }
        // Any other scheme could start a program; a drive letter is a path.
        let scheme = address.find(':').is_some_and(|at| at > 1);
        if address.is_empty() || scheme {
            return None;
        }
        let (file, section) = match address.split_once('#') {
            Some((file, section)) => (file, Some(decoded(section))),
            None => (address, None),
        };
        Some(Self::File(decoded(file), section))
    }
}

/// `text` with its `%20`s read.
fn decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let code = (bytes[at] == b'%')
            .then(|| text.get(at + 1..at + 3))
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        if let Some(byte) = code {
            out.push(byte);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_owned())
}

/// The name of the section titled `title`, as GitHub makes them.
fn section_name(title: &str) -> String {
    title
        .trim()
        .chars()
        .filter_map(|c| match c {
            ' ' => Some('-'),
            '-' | '_' => Some(c),
            c => c.is_alphanumeric().then_some(c),
        })
        .flat_map(char::to_lowercase)
        .collect()
}

/// The document's sections: title, name and heading byte.
pub(crate) fn sections(text: &str) -> Vec<(String, String, usize)> {
    let mut found: Vec<(String, String, usize)> = Vec::new();
    for heading in outline::extract_headings(text) {
        let title: String = heading
            .label(text)
            .chars()
            .filter(|c| !matches!(c, '*' | '`' | '~'))
            .collect();
        let base = section_name(&title);
        let mut name = base.clone();
        let mut count = 0;
        while found.iter().any(|(_, taken, _)| *taken == name) {
            count += 1;
            name = format!("{base}-{count}");
        }
        found.push((title, name, heading.byte_offset));
    }
    found
}

/// The heading byte of the section `name` of `text`: by its exact name,
/// else by its letters alone.
fn find_section(text: &str, name: &str) -> Option<usize> {
    let letters = |name: &str| -> String {
        let lower = name.chars().flat_map(char::to_lowercase);
        lower.filter(|c| c.is_alphanumeric()).collect()
    };
    let sections = sections(text);
    let wanted = name.to_lowercase();
    sections
        .iter()
        .find(|(_, name, _)| *name == wanted)
        .or_else(|| {
            let wanted = letters(name);
            sections
                .iter()
                .find(|(_, name, _)| !wanted.is_empty() && letters(name) == wanted)
        })
        .map(|&(_, _, byte)| byte)
}

/// The address at byte `byte` of `text`: of a link there, or written out.
fn address_at(text: &str, analysis: &Analysis, byte: usize) -> Option<String> {
    let link = analysis
        .spans()
        .iter()
        .rev()
        .find(|span| span.kind == SpanKind::Link && span.content.contains(&byte));
    if let Some(link) = link {
        return Some(link.target.to_string());
    }
    let word_end = |c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '|' | '`');
    let start = text[..byte].rfind(word_end).map_or(0, |at| {
        at + text[at..].chars().next().map_or(1, char::len_utf8)
    });
    let end = text[byte..]
        .find(word_end)
        .map_or(text.len(), |at| byte + at);
    let word = text.get(start..end)?;
    let from = ["http://", "https://", "www."]
        .iter()
        .filter_map(|scheme| word.find(scheme))
        .min()?;
    if byte < start + from {
        return None;
    }
    let word = word[from..].trim_end_matches(['.', ',', ';', ':', '!', '?', ')', ']', '*', '\'']);
    (byte < start + from + word.len()).then(|| word.to_owned())
}

/// The char under `pos` (relative to the galley), when there is one there.
pub(crate) fn char_under(galley: &egui::Galley, pos: egui::Vec2) -> Option<usize> {
    let index = galley.cursor_from_pos(pos).index;
    // The caret position nearest may be the far side of the char.
    [index, index.saturating_sub(1)].into_iter().find(|&index| {
        let left = galley.pos_from_cursor(egui::text::CCursor::new(index));
        let right = galley.pos_from_cursor(egui::text::CCursor::new(index + 1));
        left.y_range().contains(pos.y) && left.left() <= pos.x && pos.x < right.left()
    })
}

impl RustdownApp {
    /// The address of the link at char `index` of the active document.
    pub(crate) fn link_address_at(&mut self, index: usize) -> Option<String> {
        if !self.formatted_view() {
            return None;
        }
        let text = Arc::clone(&self.tab().doc.text);
        let byte = char_to_byte(&text, index);
        address_at(&text, self.tab_mut().doc.formatted_analysis(), byte)
    }

    /// The link under the pointer: a hand with Ctrl held, its address after
    /// a moment, and a Ctrl+click opens it.
    pub(crate) fn link_under_pointer(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        under: Option<usize>,
    ) {
        let Some(address) = under.and_then(|index| self.link_address_at(index)) else {
            return;
        };
        let (command, still) = ui.input(|input| {
            (
                input.modifiers.command,
                input.pointer.time_since_last_movement(),
            )
        });
        if command {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            if response.clicked() {
                self.open_link(ui.ctx(), &address);
                return;
            }
        }
        if still < HINT_DELAY {
            let wait = std::time::Duration::from_secs_f32(HINT_DELAY - still + 0.01);
            ui.ctx().request_repaint_after(wait);
        } else if !ui.input(|input| input.pointer.any_down()) {
            egui::Tooltip::always_open(
                ui.ctx().clone(),
                ui.layer_id(),
                egui::Id::new("link_hint"),
                egui::PopupAnchor::Pointer,
            )
            .gap(12.0)
            .show(|ui| {
                ui.label(&address);
                ui.weak(tr("Ctrl+click to open"));
            });
        }
    }

    /// Open a link's address.
    pub(crate) fn open_link(&mut self, ctx: &egui::Context, address: &str) {
        match Target::of(address) {
            Some(Target::Web(url)) => ctx.open_url(egui::OpenUrl::new_tab(url)),
            Some(Target::Section(name)) => self.go_to_section(ctx, &name),
            Some(Target::File(file, section)) => {
                let Some(path) = self.linked_file(&file) else {
                    self.notify(ctx, &trf("Not a text file that is there: {}", &[&file]));
                    return;
                };
                self.open_path(path);
                if let Some(section) = section {
                    self.go_to_section(ctx, &section);
                }
            }
            None => self.notify(ctx, &trf("This link cannot be opened: {}", &[&address])),
        }
    }

    /// The Markdown or text file a link names, from the document's folder.
    fn linked_file(&self, file: &str) -> Option<PathBuf> {
        let folder = self.tab().doc.path.as_deref().and_then(Path::parent);
        let path = folder.map_or_else(|| PathBuf::from(file), |folder| folder.join(file));
        let text = crate::is_markdown_path(&path) || crate::is_text_path(&path);
        (text && path.is_absolute() && path.is_file()).then_some(path)
    }

    /// Scroll to the section `name` and put the caret on its title.
    fn go_to_section(&mut self, ctx: &egui::Context, name: &str) {
        let text = Arc::clone(&self.tab().doc.text);
        let Some(byte) = find_section(&text, name) else {
            self.notify(ctx, &trf("No section “{}” in this document.", &[&name]));
            return;
        };
        let caret = byte_to_char(&text, byte);
        self.select_in_editor(ctx, caret..caret);
        // The title at the top, as from the outline.
        self.editor_ops.scroll_to_cursor = false;
        self.tab_mut().nav.pending_scroll = Some(NavScrollTarget::ByteOffset(byte));
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_told_apart() {
        let file = |name: &str, section: Option<&str>| {
            Some(Target::File(name.to_owned(), section.map(str::to_owned)))
        };
        assert_eq!(
            Target::of("#ma%20fin"),
            Some(Target::Section("ma fin".to_owned()))
        );
        assert_eq!(
            Target::of("HTTPS://a.b"),
            Some(Target::Web("HTTPS://a.b".to_owned()))
        );
        assert_eq!(
            Target::of("www.a.b"),
            Some(Target::Web("https://www.a.b".to_owned()))
        );
        assert_eq!(Target::of("a%20b.md#x"), file("a b.md", Some("x")));
        assert_eq!(Target::of("C:\\n\\a.txt"), file("C:\\n\\a.txt", None));
        for bad in [
            "file:///c:/windows/a.exe",
            "javascript:x",
            "ms-settings:x",
            "",
        ] {
            assert_eq!(Target::of(bad), None, "{bad}");
        }
    }

    #[test]
    fn sections_are_found_by_name() {
        let text = "# Été à la *mer* !\n\n## Fin\n\ntexte\n\n## Fin\n";
        let names: Vec<String> = sections(text)
            .into_iter()
            .map(|(_, name, _)| name)
            .collect();
        assert_eq!(names, ["été-à-la-mer-", "fin", "fin-1"]);
        assert_eq!(find_section(text, "fin"), text.find("## Fin"));
        assert_eq!(find_section(text, "FIN-1"), text.rfind("## Fin"));
        assert_eq!(find_section(text, "été-à-la-mer"), Some(0));
        assert_eq!(find_section(text, "rien"), None);
    }

    #[test]
    fn written_out_addresses_count_too() {
        let text = "é [lien **gras**](#x) (voir https://a.b/c?d=1). Fin www.e.f, ok";
        let analysis = crate::live_format::analyze(text);
        let at = |needle: &str| {
            let byte = text.find(needle).unwrap_or_default();
            address_at(text, &analysis, byte)
        };
        assert_eq!(at("lien").as_deref(), Some("#x"));
        assert_eq!(at("gras").as_deref(), Some("#x"));
        assert_eq!(at("a.b/c").as_deref(), Some("https://a.b/c?d=1"));
        assert_eq!(at("www").as_deref(), Some("www.e.f"));
        assert_eq!(at("voir"), None);
        assert_eq!(at("Fin"), None);
    }
}
