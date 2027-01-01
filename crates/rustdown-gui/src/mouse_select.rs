//! Selecting text with the mouse as Windows does: the second press of a
//! double click selects the word at once (within Windows' own double-click
//! time), the third the line, and dragging on goes by whole words or lines.
//!
//! egui selects only when the button goes up again, takes 0.3 s at most
//! between the clicks, and turns a double click into a tiny selection when
//! the hand moves; so the selection it makes is replaced by this one.

use std::ops::Range;

use eframe::egui::{
    self, Pos2,
    text::{CCursor, CCursorRange},
};

use crate::{
    edit_ops::{byte_to_char, char_to_byte},
    hidden_marks::View,
    live_format::Analysis,
    tab::TabId,
};

/// How far apart two clicks may be to count as a double click.
const MAX_DISTANCE: f32 = 6.0;

/// What is being selected with the button held, and the click before.
#[derive(Debug, Default)]
pub(crate) struct MouseSelect {
    tab: Option<TabId>,
    /// 1: characters, 2: words, 3: lines.
    clicks: u8,
    pressed_at: f64,
    pressed_pos: Pos2,
    pointer: Pos2,
    /// The word or line first clicked (chars).
    anchor: Range<usize>,
    range: Option<CCursorRange>,
    active: bool,
}

/// Where the pointer is on the text.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Hit {
    /// The char under it, or the last one before it on its row.
    pub(crate) char_index: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    Blank,
    Word,
    Sign(char),
    Break,
}

fn class(c: char) -> Class {
    match c {
        '\r' | '\n' => Class::Break,
        c if c.is_whitespace() => Class::Blank,
        // `l'été` and `aujourd'hui` are one word.
        c if c.is_alphanumeric() || matches!(c, '_' | '\'' | '’') => Class::Word,
        c => Class::Sign(c),
    }
}

/// The word (or run of spaces or signs) at byte `at` of `text`, as one sees
/// it: `hidden` marks are neither part of it nor its end.
fn word_at(text: &str, hidden: &[Range<usize>], at: usize) -> Range<usize> {
    let marks_at = |byte: usize| hidden.iter().find(|run| run.contains(&byte));
    let marks_before = |byte: usize| hidden.iter().find(|run| run.end == byte);
    let line_start = text[..at].rfind('\n').map_or(0, |at| at + 1);
    // Past the end of a line: its last word.
    let mut first = at;
    while first > line_start
        && (marks_at(first).is_some()
            || text[first..]
                .chars()
                .next()
                .is_none_or(|c| class(c) == Class::Break))
    {
        first = text[..first]
            .chars()
            .next_back()
            .map_or(0, |c| first - c.len_utf8());
    }
    let Some(kind) = text[first..].chars().next().map(class) else {
        return at..at;
    };
    if kind == Class::Break || marks_at(first).is_some() {
        return at..at;
    }
    let (mut start, mut from) = (first, first);
    loop {
        while let Some(run) = marks_before(from).filter(|run| run.start >= line_start) {
            from = run.start;
        }
        match text[..from].chars().next_back() {
            Some(c) if class(c) == kind => {
                from -= c.len_utf8();
                start = from;
            }
            _ => break,
        }
    }
    let (mut end, mut to) = (first, first);
    loop {
        while let Some(run) = marks_at(to) {
            to = run.end;
        }
        match text[to..].chars().next() {
            Some(c) if class(c) == kind => {
                to += c.len_utf8();
                end = to;
            }
            _ => break,
        }
    }
    // Quotes around a word are not in it.
    if kind == Class::Word {
        let word = &text[start..end];
        let quote = |c| matches!(c, '\'' | '’');
        let inside = word.trim_matches(quote);
        if !inside.is_empty() {
            start += word.len() - word.trim_start_matches(quote).len();
            end = start + inside.len();
        }
    }
    start..end
}

/// The text of the line holding byte `at`, without its marks and break.
fn line_at(text: &str, view: Option<&View<'_>>, at: usize) -> Range<usize> {
    let start = text[..at].rfind('\n').map_or(0, |at| at + 1);
    let end = text[at..].find('\n').map_or(text.len(), |to| at + to);
    let end = if text[start..end].ends_with('\r') {
        end - 1
    } else {
        end
    };
    let start = view.map_or(start, |view| view.content_start(at));
    start.min(end)..end
}

impl MouseSelect {
    /// This pass's selection by mouse, in place of the editor's; `cursor`
    /// is what the editor made of it.  `analysis`: the formatting, when its
    /// marks are hidden.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn update(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        tab: TabId,
        text: &str,
        analysis: Option<&Analysis>,
        hit: Option<Hit>,
        cursor: Option<CCursorRange>,
    ) -> Option<CCursorRange> {
        let (pressed, down, shift, time, pos) = ui.input(|input| {
            (
                input.pointer.primary_pressed(),
                input.pointer.primary_down(),
                input.modifiers.shift,
                input.time,
                input.pointer.interact_pos(),
            )
        });
        if self.tab != Some(tab) {
            *self = Self {
                tab: Some(tab),
                ..Self::default()
            };
        }
        // (A quick click can go down and up within one frame.)
        let starts = pressed && response.contains_pointer();
        if starts {
            let pos = pos?;
            if shift {
                self.active = false;
                self.clicks = 0;
                return None;
            }
            let again = time - self.pressed_at <= crate::windows_integration::double_click_time()
                && pos.distance(self.pressed_pos) <= MAX_DISTANCE;
            self.clicks = if again { self.clicks % 3 + 1 } else { 1 };
            self.pressed_at = time;
            self.pressed_pos = pos;
            self.active = down;
        } else if !self.active {
            return None;
        } else if !down {
            // Up: as it was, whatever the editor makes of the click.
            self.active = false;
            return self.range;
        }
        if self.clicks <= 1 {
            self.range = cursor;
            return None;
        }
        if !starts && pos.is_none_or(|pos| pos == self.pointer) {
            return self.range;
        }
        self.pointer = pos.unwrap_or(self.pointer);
        let Some(hit) = hit else {
            return self.range;
        };
        let at = char_to_byte(text, hit.char_index);
        let view = analysis.map(|analysis| View::new(text, analysis));
        let unit = if self.clicks == 2 {
            word_at(text, view.as_ref().map_or(&[], View::hidden_runs), at)
        } else {
            line_at(text, view.as_ref(), at)
        };
        let unit = byte_to_char(text, unit.start)..byte_to_char(text, unit.end);
        if starts {
            self.anchor = unit.clone();
        }
        let (fixed, moving) = if unit.start < self.anchor.start {
            (self.anchor.end, unit.start)
        } else {
            (self.anchor.start, unit.end.max(self.anchor.end))
        };
        self.range = Some(CCursorRange {
            primary: CCursor::new(moving),
            secondary: CCursor::new(fixed),
            h_pos: None,
        });
        self.range
    }
}

/// Where `pos` (relative to the galley) is on the text.
pub(crate) fn hit(galley: &egui::Galley, pos: egui::Vec2) -> Hit {
    Hit {
        char_index: crate::links::char_under(galley, pos)
            .unwrap_or_else(|| galley.cursor_from_pos(pos).index),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, at: &str) -> String {
        let analysis = crate::live_format::analyze(text);
        let hidden = analysis.hidden(text);
        let byte = text.find(at).unwrap_or_default();
        text[word_at(text, &hidden, byte)].to_owned()
    }

    #[test]
    fn words_are_what_one_sees() {
        let text = "l'été **gras** et *dé*but db_bias, (fin) 'cité' aujourd'hui.\r\nbas";
        assert_eq!(word(text, "été"), "l'été");
        assert_eq!(word(text, "ras"), "gras");
        assert_eq!(word(text, "but"), "dé*but");
        assert_eq!(word(text, "bias"), "db_bias");
        assert_eq!(word(text, "fin"), "fin");
        assert_eq!(word(text, "cité"), "cité");
        assert_eq!(word(text, "hui"), "aujourd'hui");
        assert_eq!(word(text, "\r\n"), ".");
        assert_eq!(word(text, " et"), " ");
        assert_eq!(word("# a\n\nb", "\nb"), "");
        assert_eq!(word("", "x"), "");
    }

    #[test]
    fn lines_are_taken_without_their_marks() {
        let text = "a\r\n- **b** c\r\nd";
        let analysis = crate::live_format::analyze(text);
        let view = View::new(text, &analysis);
        let at = text.find('c').unwrap_or_default();
        assert_eq!(&text[line_at(text, Some(&view), at)], "b** c");
        assert_eq!(&text[line_at(text, None, at)], "- **b** c");
    }
}
