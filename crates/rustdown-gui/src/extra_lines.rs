//! Edit → Remove extra empty lines: Windows' Notepad writes several empty
//! lines between the blocks of a Markdown file and does not show them.
//! They are part of the file, so they are only taken out when asked to; a
//! note says so when such a file is opened.

use crate::lang::tr;
use std::sync::Arc;

use eframe::egui;

use crate::{RustdownApp, edit_ops, live_format::Analysis};

pub(crate) const LABEL: &str = "Remove extra empty lines";

/// This many empty lines between two blocks are more than anyone needs.
const MANY: usize = 3;

/// The lines of `text` with their breaks, and whether each is empty (never
/// in a code block, where empty lines are code).
fn lines<'a>(
    text: &'a str,
    analysis: Option<&'a Analysis>,
) -> impl Iterator<Item = (&'a str, bool)> + 'a {
    let mut start = 0;
    text.split_inclusive('\n').map(move |line| {
        let code = analysis.is_some_and(|analysis| analysis.in_code_block(start));
        start += line.len();
        (line, line.trim().is_empty() && !code)
    })
}

/// `text` with one empty line wherever there are several, and none at its
/// start and end; and where byte `caret` is then.
fn squeezed(text: &str, caret: usize, analysis: Option<&Analysis>) -> (String, usize) {
    let mut out = String::with_capacity(text.len());
    let mut new_caret = None;
    let mut waiting: Option<&str> = None;
    let mut at = 0;
    for (line, empty) in lines(text, analysis) {
        if empty {
            if !out.is_empty() {
                waiting.get_or_insert(line);
            }
        } else {
            out.push_str(waiting.take().unwrap_or_default());
            if caret < at + line.len() {
                new_caret.get_or_insert_with(|| out.len() + caret.saturating_sub(at));
            }
            out.push_str(line);
        }
        at += line.len();
    }
    let caret = new_caret.unwrap_or(out.len());
    (out, caret)
}

/// Whether nearly all blocks of `text` are [`MANY`] or more empty lines
/// apart: not someone's own spacing here and there.
fn has_extra(text: &str, analysis: Option<&Analysis>) -> bool {
    let (mut gaps, mut wide, mut run, mut started) = (0, 0, 0, false);
    for (_, empty) in lines(text, analysis) {
        if empty {
            run += 1;
            continue;
        }
        if started && run > 0 {
            gaps += 1;
            wide += usize::from(run >= MANY);
        }
        started = true;
        run = 0;
    }
    gaps >= 3 && wide * 4 >= gaps * 3
}

impl RustdownApp {
    /// Whether the document is Markdown (in a `.txt`, indented lines are
    /// not code).
    fn is_markdown_document(&self) -> bool {
        let path = self.tab().doc.path.as_deref();
        !path.is_some_and(crate::is_text_path)
    }

    pub(crate) fn remove_extra_lines(&mut self, ctx: &egui::Context) {
        if !self.mode.uses_editor() {
            return;
        }
        let markdown = self.is_markdown_document();
        let text = Arc::clone(&self.tab().doc.text);
        let caret = edit_ops::char_to_byte(&text, self.editor_selection(ctx).end);
        let analysis = self.tab_mut().doc.formatted_analysis();
        let (new, caret) = squeezed(&text, caret, markdown.then_some(analysis));
        if new == *text {
            self.notify(ctx, tr("There are no extra empty lines."));
            return;
        }
        self.replace_text_undoable(ctx, 0..text.len(), &new, caret..caret);
        self.editor_ops.scroll_to_caret = true;
        self.focus_editor = true;
        ctx.request_repaint();
    }

    /// Once per tab: a note when its file came with extra empty lines.
    pub(crate) fn note_extra_lines(&mut self, ctx: &egui::Context) {
        if std::mem::replace(&mut self.tab_mut().extra_lines_checked, true)
            || self.tab().doc.path.is_none()
            || !self.formatted_view()
        {
            return;
        }
        let text = Arc::clone(&self.tab().doc.text);
        if has_extra(&text, Some(self.tab_mut().doc.formatted_analysis())) {
            self.notify(
                ctx,
                tr("This file has many empty lines. Edit > Remove extra empty lines tidies it."),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live_format::analyze;

    #[test]
    fn notepads_file_gets_one_empty_line_between_blocks() {
        let gap = "\r\n".repeat(5);
        let text = format!(
            "# Titre\r\n{gap}## Sous-titre\r\n{gap}* a\r\n* b\r\n{gap}1. c\r\n{gap}texte\r\n\r\n\r\n\r\n<i>~~x~~</i>\r\n{gap}"
        );
        let analysis = analyze(&text);
        assert!(has_extra(&text, Some(&analysis)));
        let caret = text.find("texte").unwrap_or_default() + 2;
        let (new, caret) = squeezed(&text, caret, Some(&analysis));
        assert_eq!(
            new,
            "# Titre\r\n\r\n## Sous-titre\r\n\r\n* a\r\n* b\r\n\r\n1. c\r\n\r\ntexte\r\n\r\n<i>~~x~~</i>\r\n"
        );
        assert!(new[caret..].starts_with("xte"));
        assert!(!has_extra(&new, Some(&analyze(&new))));
    }

    #[test]
    fn code_and_ones_own_spacing_stay() {
        let text = "a\n\nb\n\n\n\n\n```\nx\n\n\n\ny\n```\n\nc\n\nd\n";
        let analysis = analyze(text);
        assert!(!has_extra(text, Some(&analysis)), "one wide gap only");
        let (new, _) = squeezed(text, 0, Some(&analysis));
        assert_eq!(new, "a\n\nb\n\n```\nx\n\n\n\ny\n```\n\nc\n\nd\n");
        assert_eq!(squeezed("\n\n", 1, None), (String::new(), 0));
        // A caret on a removed line goes to the next text.
        assert_eq!(squeezed("a\n\n\n\nb", 4, None), ("a\n\nb".to_owned(), 3));
    }
}
