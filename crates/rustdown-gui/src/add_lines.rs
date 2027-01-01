//! Edit → Add 30 lines, and its toolbar button: room to write, as if Enter
//! had been held down for a while, without cutting a sentence in two or
//! starting list items.

use std::sync::Arc;

use eframe::egui;

use crate::{
    RustdownApp, edit_ops,
    hidden_marks::View,
    live_format::{Analysis, Row},
};

/// How many empty lines are added.
pub(crate) const COUNT: usize = 30;
pub(crate) const LABEL: &str = "Add 30 lines";

/// Where the lines go for a caret at byte `caret` of `text`: above its
/// line when it is at the very start of it, else below.  With the
/// formatting (`analysis`) also below a whole table, diagram or underlined
/// title.  Returns the byte, and whether that is above the caret's line.
fn place(text: &str, caret: usize, analysis: Option<&Analysis>) -> (usize, bool) {
    let line_start = text[..caret].rfind('\n').map_or(0, |at| at + 1);
    let end_of_line = |from: usize| {
        let end = text[from..].find('\n').map_or(text.len(), |at| from + at);
        if end > from && text[..end].ends_with('\r') {
            end - 1
        } else {
            end
        }
    };
    let end = end_of_line(caret);
    let Some(analysis) = analysis else {
        return if caret == line_start && end > caret {
            (line_start, true)
        } else {
            (end, false)
        };
    };
    if let Some(block) = analysis.block_end(caret) {
        return (end_of_line(block), false);
    }
    let start = View::new(text, analysis).content_start(caret);
    if caret <= start && end > start {
        return (line_start, true);
    }
    if let Some(next) = text[end..].find('\n').map(|at| end + at + 1)
        && analysis.row(next) == Row::Underline
    {
        return (end_of_line(next), false);
    }
    (end, false)
}

impl RustdownApp {
    /// Add [`COUNT`] empty lines at the caret, as one undoable edit; the
    /// caret goes after them, as it does with Enter.
    pub(crate) fn add_lines(&mut self, ctx: &egui::Context) {
        if !self.mode.uses_editor() {
            return;
        }
        let formatted = self.formatted_view();
        let selection = self.editor_selection(ctx);
        let text = Arc::clone(&self.tab().doc.text);
        let caret = edit_ops::char_to_byte(&text, selection.end);
        let eol = self.tab().doc.line_ending.as_str();
        let analysis = formatted.then(|| self.tab_mut().doc.formatted_analysis());
        let (at, above) = place(&text, caret, analysis);
        let lines = eol.repeat(COUNT);
        let to = if above { caret } else { at } + lines.len();
        self.replace_text_undoable(ctx, at..at, &lines, to..to);
        self.editor_ops.scroll_to_caret = true;
        self.focus_editor = true;
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The text with `+` where the lines go, for a caret at `|`.
    fn placed(marked: &str, formatted: bool) -> String {
        let caret = marked.find('^').unwrap_or_default();
        let mut text = marked.replace('^', "");
        let analysis = crate::live_format::analyze(&text);
        let (at, _) = place(&text, caret, formatted.then_some(&analysis));
        text.insert(at, '+');
        text
    }

    #[test]
    fn lines_go_around_what_is_there() {
        for (from, to) in [
            ("un m^ot\nb", "un mot+\nb"),
            ("un mot\r\nb^", "un mot\r\nb+"),
            ("a\r\nun m^ot\r\nb", "a\r\nun mot+\r\nb"),
            ("a\n^mot\nb", "a\n+mot\nb"),
            ("a\n^\nb", "a\n+\nb"),
            ("", "+"),
            ("# ^Titre\nb", "+# Titre\nb"),
            ("- a **b^** c\n- d", "- a **b** c+\n- d"),
            ("Ti^tre\n===\nb", "Titre\n===+\nb"),
            (
                "| a | b |\n|---|---|\n| ^c | d |\n| e | f |\n\nx",
                "| a | b |\n|---|---|\n| c | d |\n| e | f |+\n\nx",
            ),
        ] {
            assert_eq!(placed(from, true), to);
        }
        assert_eq!(placed("# ^Titre", false), "# Titre+");
        assert_eq!(placed("a\n^Titre", false), "a\n+Titre");
    }

    #[test]
    fn one_undo_takes_them_back() {
        let ctx = egui::Context::default();
        let mut app = RustdownApp::default();
        app.tab_mut().doc.text = Arc::new("a\nb\n".to_owned());
        app.select_in_editor(&ctx, 1..1);
        app.add_lines(&ctx);
        let text = app.tab().doc.text.replace("\r\n", "\n");
        assert_eq!(text, format!("a{}\nb\n", "\n".repeat(COUNT)));
        let caret = app.editor_selection(&ctx).end;
        let line = edit_ops::line_col(&app.tab().doc.text, caret);
        assert_eq!(line, (COUNT + 1, 1));
    }
}
