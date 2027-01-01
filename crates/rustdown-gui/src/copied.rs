#![forbid(unsafe_code)]
//! What Ctrl+C takes from the formatted view: the text as one sees it for
//! every other app, and the same selection as Markdown, whole (`gras**`
//! gets its opening marks), for pasting back with its formatting.

use std::ops::Range;

use super::{
    Analysis, Decoration, Part, Spacer, Span, SpanKind, content_end, flag, table_line_parts,
};

/// A selection, ready for the clipboard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Copied {
    /// What one sees, without any Markdown.
    pub(crate) plain: String,
    /// The selection as Markdown, unless that is the same or makes no sense
    /// by itself (some rows of a table, a piece of code).
    pub(crate) markdown: Option<String>,
}

impl Analysis {
    /// Bytes `select` of `text` for the clipboard.
    #[must_use]
    pub(crate) fn copied(&self, text: &str, select: &Range<usize>) -> Copied {
        let select = self.with_first_marks(text, select);
        let plain = self.plain(text, &select);
        let markdown = self
            .markdown(text, &select)
            .filter(|markdown| *markdown != plain);
        Copied { plain, markdown }
    }

    /// Start, end of the content and end of line `index`.
    fn line_bounds(&self, text: &str, index: usize) -> (usize, usize, usize) {
        let start = self.lines[index].start as usize;
        let end = self
            .lines
            .get(index + 1)
            .map_or(self.len, |next| next.start as usize);
        (start, content_end(text.as_bytes(), start, end), end)
    }

    /// Several lines: with the marks of the first one (its bullet), when
    /// all its text is selected.  And never half a marker or an escape
    /// (`\*`).
    fn with_first_marks(&self, text: &str, select: &Range<usize>) -> Range<usize> {
        let mut start = select.start;
        let several = text[select.clone()].trim_end().contains('\n');
        let line = self.line_of_byte(start);
        if start < select.end && line < self.lines.len() {
            let marks = flag::MARK | flag::INDENT | flag::BOX;
            let only_marks = self
                .line_runs(line)
                .take_while(|(range, _)| range.start < start)
                .all(|(_, f)| f & marks != 0);
            let in_marker = self
                .line_runs(line)
                .skip_while(|(range, _)| range.end <= start)
                .take_while(|(_, f)| f & flag::MARK != 0)
                .any(|(_, f)| f & flag::BOX != 0);
            if only_marks && (several || in_marker) {
                start = self.lines[line].start as usize;
            }
        }
        if start > 0 && text.as_bytes()[start - 1] == b'\\' && self.is_mark(start - 1) {
            start -= 1;
        }
        start..select.end
    }

    fn is_mark(&self, byte: usize) -> bool {
        let run = self.runs.partition_point(|run| run.0 as usize <= byte);
        run > 0 && self.runs[run - 1].1 & flag::MARK != 0
    }

    fn is_fence(&self, line: usize) -> bool {
        let line = line as u32;
        self.fences
            .iter()
            .any(|&(open, close)| open == line || close == Some(line))
    }

    // ── For the others ──────────────────────────────────────────────────

    fn plain(&self, text: &str, select: &Range<usize>) -> String {
        let mut out = String::with_capacity(select.len());
        // Whether the last line seen shows nothing and is left out.
        let mut skipped = false;
        for index in self.line_of_byte(select.start)..self.lines.len() {
            let (start, content, end) = self.line_bounds(text, index);
            if start >= select.end {
                break;
            }
            let (from, to) = (select.start.max(start), select.end.min(end));
            let table = self
                .tables
                .iter()
                .find(|table| (table.first_line..=table.last_line).contains(&(index as u32)));
            skipped = self.is_fence(index)
                || self.lines[index].spacer == Spacer::Small
                || table.is_some_and(|table| table.delimiter_line == index as u32);
            if skipped {
                continue;
            }
            if table.is_some() {
                self.plain_row(text, index, from..to, &mut out);
            } else {
                self.plain_line(text, index, from..to.min(content), &mut out);
                let code = self.lines[index].code;
                if to > content && !code {
                    // Two spaces before a line break are a mark too.
                    out.truncate(out.trim_end_matches(' ').len());
                    // And so is a `\` there.
                    let line = &text[from.min(content)..content];
                    let signs = line.len() - line.trim_end_matches('\\').len();
                    let more = !text[end..].lines().next().unwrap_or("").trim().is_empty();
                    if signs % 2 == 1 && more && out.ends_with('\\') {
                        out.pop();
                    }
                }
            }
            out.push_str(&text[content.max(from).min(to)..to]);
        }
        if skipped && !text[select.clone()].ends_with('\n') {
            out.truncate(out.trim_end_matches(['\r', '\n']).len());
        }
        out
    }

    /// The cells of a table row, with a tab between them (as Excel wants).
    fn plain_row(&self, text: &str, index: usize, select: Range<usize>, out: &mut String) {
        let mut first = true;
        for (range, part) in table_line_parts(text, self, index) {
            if !matches!(part, Part::Cell(_))
                || range.end <= select.start
                || range.start >= select.end
            {
                continue;
            }
            if !std::mem::take(&mut first) {
                out.push('\t');
            }
            let mut cell = String::new();
            let piece = range.start.max(select.start)..range.end.min(select.end);
            self.plain_line(text, index, piece.clone(), &mut cell);
            out.push_str(if piece == select { &cell } else { cell.trim() });
        }
    }

    /// What one sees of `select`, in the text of line `index`.
    fn plain_line(&self, text: &str, index: usize, select: Range<usize>, out: &mut String) {
        for (range, flags) in self.line_runs(index) {
            let piece = range.start.max(select.start)..range.end.min(select.end);
            if piece.start >= piece.end {
                continue;
            }
            if flags & flag::MARK == 0 {
                out.push_str(&text[piece]);
                continue;
            }
            let decoration = self
                .decorations
                .iter()
                .filter(|placed| placed.line as usize == index)
                .find(|placed| self.byte_of(text, index, placed.char_index) == piece.start);
            match decoration.map(|placed| placed.decoration) {
                Some(Decoration::Bullet { .. }) => out.push_str("- "),
                Some(Decoration::Checkbox { checked, .. }) => {
                    out.push_str(if checked { "\u{2611} " } else { "\u{2610} " });
                }
                Some(Decoration::Rule) => out.push_str("---"),
                _ => {}
            }
        }
    }

    fn byte_of(&self, text: &str, line: usize, char_index: u32) -> usize {
        let start = self.lines[line].start as usize;
        let chars = char_index.saturating_sub(self.lines[line].start_char) as usize;
        text[start..]
            .char_indices()
            .nth(chars)
            .map_or(text.len(), |(at, _)| start + at)
    }

    // ── For ourselves ───────────────────────────────────────────────────

    fn markdown(&self, text: &str, select: &Range<usize>) -> Option<String> {
        let mut select = select.clone();
        let first = self.line_of_byte(select.start);
        let last = self.line_of_byte(select.end.saturating_sub(1).max(select.start));
        // A table: its rows with the heading ones, or none.
        for table in &self.tables {
            let (top, bottom) = (table.first_line as usize, table.last_line as usize);
            if last < top || first > bottom || first == last {
                continue;
            }
            if first > top || last <= table.delimiter_line as usize {
                return None;
            }
            if first == top {
                select.start = self.line_bounds(text, top).0;
            }
            if last <= bottom {
                select.end = select.end.max(self.line_bounds(text, last).1);
            }
        }
        // Code: all in it is just code; else it takes its fences along.
        let (mut before, mut after) = (String::new(), String::new());
        let fence = |line: usize| {
            self.fences.iter().find(|&&(open, close)| {
                open as usize <= line && close.is_none_or(|close| line <= close as usize)
            })
        };
        let in_code = |line: usize| self.lines[line].code;
        if in_code(first) {
            let end = fence(first).map(|&(_, close)| close);
            let ends_inside = match end {
                Some(Some(close)) => last <= close as usize,
                Some(None) => true,
                None => (first..=last).all(in_code),
            };
            let whole = fence(first).is_some_and(|&(open, close)| {
                open as usize == first && close.is_some_and(|close| close as usize == last)
            });
            if ends_inside && !whole {
                return None;
            }
            if let Some(&(open, _)) = fence(first) {
                let (start, content, end) = self.line_bounds(text, open as usize);
                if first == open as usize {
                    select.start = start;
                } else {
                    before.push_str(&text[start..content]);
                    before.push_str(&text[content..end]);
                }
            }
        }
        if in_code(last)
            && let Some(&(open, close)) = fence(last)
        {
            let (start, content, end) = self.line_bounds(text, open as usize);
            if close.is_some_and(|close| close as usize == last) {
                select.end = select.end.max(self.line_bounds(text, last).1);
            } else {
                if !text[select.clone()].ends_with('\n') {
                    after.push_str(&text[content..end]);
                }
                let line = text[start..content].trim_start();
                let signs = line.len() - line.trim_start_matches(['`', '~']).len();
                after.push_str(&line[..signs]);
            }
        }

        // Marks cut off from their text go; text cut off from its marks
        // gets them back.
        let (mut openings, mut closings) = (String::new(), Vec::new());
        let mut left_out: Vec<Range<usize>> = Vec::new();
        for span in &self.spans {
            let Span { outer, content, .. } = span;
            if outer.end <= select.start || outer.start >= select.end {
                continue;
            }
            if select.start <= outer.start && outer.end <= select.end {
                continue;
            }
            let (opening, closing) = (outer.start..content.start, content.end..outer.end);
            let touched = content.start < select.end
                && select.start < content.end
                && span.kind != SpanKind::Image;
            if !touched || outer.start < select.start {
                left_out.push(opening.clone());
            }
            if !touched || outer.end > select.end {
                left_out.push(closing.clone());
            }
            if touched && outer.start < select.start {
                openings.push_str(&text[opening]);
            }
            if touched && outer.end > select.end {
                closings.push(&text[closing]);
            }
        }
        let mut body = String::with_capacity(select.len());
        for (at, c) in text[select.clone()].char_indices() {
            let at = select.start + at;
            if !left_out.iter().any(|range| range.contains(&at)) {
                body.push(c);
            }
        }
        // `** gras**` is not bold: the spaces go outside.
        let inner = if openings.is_empty() {
            body.as_str()
        } else {
            body.trim_start()
        };
        let lead = &body[..body.len() - inner.len()];
        let trimmed = if closings.is_empty() {
            inner
        } else {
            inner.trim_end()
        };
        let trail = &inner[trimmed.len()..];
        if trimmed.is_empty() {
            return None;
        }
        let closings: String = closings.into_iter().rev().collect();
        Some(format!(
            "{before}{lead}{openings}{trimmed}{closings}{trail}{after}"
        ))
    }
}

#[cfg(test)]
#[path = "copied_tests.rs"]
mod tests;
