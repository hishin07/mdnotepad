//! Editing with the Markdown marks always hidden, as in a word processor:
//! where the caret may stand, and what typing, Backspace, Delete, Enter and
//! the formatting commands do next to marks nobody sees.
//!
//! Everything here works on bytes of the document text and its
//! [`Analysis`]; nothing depends on egui.  The rule for every edit: the
//! text one sees changes by exactly what was typed or deleted, and no mark
//! ever shows up.  Where an edit could break a mark (a space typed at the
//! end of `**bold**` ends it for Markdown), the places around the marks are
//! tried and the first that keeps the visible text right is taken.

use std::ops::Range;

use crate::live_format::{Analysis, Row, Span, SpanKind, analyze};

/// The text after an edit, and the caret in it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Outcome {
    pub(crate) text: String,
    /// The selection (start = end for a caret).
    pub(crate) select: Range<usize>,
    pub(crate) resume: Option<Resume>,
    pub(crate) pending: Pending,
}

/// Spaces typed at the end of bold text stand after its marks; typing on
/// at `caret` takes them back in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Resume {
    caret: usize,
    /// The closing marks in front of the spaces.
    marks: Range<usize>,
}

impl Resume {
    /// Whether typing on would go on in `kind`.
    pub(crate) fn ends(&self, text: &str, kind: SpanKind) -> bool {
        text.get(self.marks.clone())
            .is_some_and(|marks| marks.contains(mark_of(kind)))
    }
}

/// Formatting switched on or off at the caret, for the next text typed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Pending {
    pub(crate) caret: usize,
    kinds: Vec<SpanKind>,
}

impl Pending {
    /// Switch `kind` over at `caret`; the change is dropped with the caret
    /// elsewhere.
    pub(crate) fn toggle(&mut self, caret: usize, kind: SpanKind) {
        if self.caret != caret {
            self.kinds.clear();
        }
        self.caret = caret;
        if let Some(at) = self.kinds.iter().position(|&k| k == kind) {
            self.kinds.remove(at);
        } else {
            self.kinds.push(kind);
        }
    }

    pub(crate) const fn is_empty(&self) -> bool {
        self.kinds.is_empty()
    }
}

/// An edit of the user's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action<'a> {
    Insert(&'a str),
    Enter,
    /// `true`: by word.
    Backspace(bool),
    Delete(bool),
}

/// How a caret got where it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Move {
    /// One character or word (an arrow key).
    StepBack,
    StepForward,
    /// Any other way up / down.
    Back,
    Forward,
    /// A click.
    Jump,
}

/// What a byte of the old text becomes in [`View::rebuild`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fate {
    Keep,
    Drop,
    /// The opening / closing mark of formatting that lost text at its edge:
    /// kept, but not next to a space.
    Open,
    Close,
}

const fn is_blank(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t')
}

const fn mark_of(kind: SpanKind) -> &'static str {
    match kind {
        SpanKind::Strong => "**",
        SpanKind::Emphasis => "*",
        SpanKind::Strike => "~~",
        SpanKind::Code => "`",
        SpanKind::Link | SpanKind::Image => "",
    }
}

/// The characters one sees, without spaces and line breaks (an edit may
/// move those around marks).
fn essence(text: &str, hidden: &[Range<usize>]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for range in hidden {
        out.extend(text[at..range.start].chars().filter(|c| !c.is_whitespace()));
        at = range.end;
    }
    out.extend(text[at..].chars().filter(|c| !c.is_whitespace()));
    out
}

fn essence_of(text: &str) -> String {
    essence(text, &analyze(text).hidden(text))
}

/// `done` with its caret inside the formatting that ends at it, where
/// typing goes on in it.
fn settled(mut done: Outcome) -> Outcome {
    if done.resume.is_some() || !done.select.is_empty() {
        return done;
    }
    let caret = done.select.start;
    let analysis = analyze(&done.text);
    let view = View::new(&done.text, &analysis);
    if let Some(zone) = view.zone(caret)
        && zone.start <= caret
        && caret <= zone.end
    {
        done.select = zone.end..zone.end;
    } else if let Some(run) = view.run_at(caret)
        && run.start < caret
        && view.closes_style(run.start..caret)
    {
        done.select = run.start..run.start;
    }
    done
}

/// A document with its marks.
pub(crate) struct View<'a> {
    text: &'a str,
    analysis: &'a Analysis,
    hidden: Vec<Range<usize>>,
}

impl<'a> View<'a> {
    pub(crate) fn new(text: &'a str, analysis: &'a Analysis) -> Self {
        let hidden = analysis.hidden(text);
        Self {
            text,
            analysis,
            hidden,
        }
    }

    /// The hidden marks (bytes), in order.
    pub(crate) fn hidden_runs(&self) -> &[Range<usize>] {
        &self.hidden
    }

    // ── Where things are ────────────────────────────────────────────────

    fn line_start(&self, pos: usize) -> usize {
        self.text[..pos].rfind('\n').map_or(0, |at| at + 1)
    }

    /// End of the line's text, before its line break.
    fn line_end(&self, pos: usize) -> usize {
        let end = self.text[pos..]
            .find('\n')
            .map_or(self.text.len(), |at| pos + at);
        if end > pos && end < self.text.len() && self.text.as_bytes()[end - 1] == b'\r' {
            end - 1
        } else {
            end
        }
    }

    fn next_line(&self, pos: usize) -> Option<usize> {
        self.text[pos..].find('\n').map(|at| pos + at + 1)
    }

    /// End of the text of the line before the one holding `pos`.
    fn previous_end(&self, pos: usize) -> Option<usize> {
        let start = self.line_start(pos);
        (start > 0).then(|| {
            let end = start - 1;
            end - usize::from(self.text[..end].ends_with('\r'))
        })
    }

    /// The marks touching `pos`.
    fn run_at(&self, pos: usize) -> Option<Range<usize>> {
        let index = self.hidden.partition_point(|range| range.end < pos);
        self.hidden
            .get(index)
            .filter(|range| range.start <= pos)
            .cloned()
    }

    /// The marks that start a line, with its indentation: the caret stands
    /// after them, never before.
    fn zone(&self, pos: usize) -> Option<Range<usize>> {
        let (start, end) = (self.line_start(pos), self.line_end(pos));
        let first = self.hidden.partition_point(|range| range.end <= start);
        let run = self
            .hidden
            .get(first)
            .filter(|run| run.start < end.max(1))?;
        if run.start < start {
            return None;
        }
        if self.text.as_bytes()[start..run.start]
            .iter()
            .all(|&b| is_blank(b))
        {
            Some(start..run.end)
        } else if self.analysis.is_box(run.start) {
            // `1. [ ] task`: the number shows.
            Some(run.clone())
        } else {
            None
        }
    }

    /// The hidden quote, list and heading marks of the line holding `pos`.
    fn block_prefix(&self, pos: usize) -> Option<Range<usize>> {
        if self.analysis.row(pos) != Row::Text {
            return None;
        }
        let zone = self.zone(pos)?;
        let start = self.line_start(pos);
        if zone.start > start {
            // The box of a numbered task, and the space after it.
            return Some(zone.start..zone.end.min(zone.start + "[ ] ".len()));
        }
        let len = crate::md_commands::block_prefix_len(&self.text[start..self.line_end(pos)]);
        let end = (start + len).min(zone.end);
        // Marks, not just indentation.
        let marks = self
            .hidden
            .iter()
            .any(|run| run.start < end && run.end > zone.start);
        (marks && end > zone.start).then_some(zone.start..end)
    }

    /// Where the text of the line holding `pos` starts for the caret.
    pub(crate) fn content_start(&self, pos: usize) -> usize {
        self.zone(pos)
            .map_or_else(|| self.line_start(pos), |zone| zone.end)
    }

    fn spans(&self) -> &'a [Span] {
        self.analysis.spans()
    }

    /// Whether anything in `range` can be seen.
    fn shows(&self, range: Range<usize>) -> bool {
        let mut at = range.start;
        for run in &self.hidden {
            if run.end <= at {
                continue;
            }
            if run.start > at || at >= range.end {
                break;
            }
            at = run.end;
        }
        at < range.end
    }

    /// The formatting the caret at `pos` is in.
    pub(crate) fn kinds_at(&self, pos: usize) -> Vec<SpanKind> {
        self.spans()
            .iter()
            .filter(|span| span.content.start <= pos && pos <= span.content.end)
            .map(|span| span.kind)
            .collect()
    }

    /// The link around `pos` or the selection.
    pub(crate) fn link_at(&self, select: &Range<usize>) -> Option<&'a Span> {
        self.spans().iter().find(|span| {
            span.kind == SpanKind::Link
                && span.outer.start <= select.start
                && select.end <= span.outer.end
        })
    }

    // ── The caret ───────────────────────────────────────────────────────

    /// The position for a caret that landed at `pos`.
    pub(crate) fn snap(&self, pos: usize, how: Move) -> usize {
        let back = matches!(how, Move::StepBack | Move::Back);
        let forward = matches!(how, Move::StepForward | Move::Forward);
        match self.analysis.row(pos) {
            Row::Text => {}
            Row::Rule => return self.line_end(pos),
            row => {
                // No caret on the line of a fence, except after a block
                // that ends the document.
                let (next, previous) = (self.next_line(pos), self.previous_end(pos));
                let into_next = forward || (row == Row::FenceOpen && !back);
                let target = if into_next {
                    next.or_else(|| (row == Row::FenceOpen).then_some(previous).flatten())
                } else if back || next.is_some() {
                    previous.or(next)
                } else {
                    None
                };
                let Some(target) = target else {
                    return self.line_end(pos);
                };
                if self.analysis.row(target) == Row::Text {
                    return self.snap(target, Move::Jump);
                }
                // A fence next to a fence (an empty block): stay put.
                return if row == Row::FenceOpen && target < pos {
                    self.line_end(pos)
                } else {
                    target
                };
            }
        }
        if let Some(zone) = self.zone(pos)
            && zone.start <= pos
            && pos <= zone.end
        {
            return zone.end;
        }
        match self.run_at(pos) {
            Some(run) if self.ends_link_or_code(&run) => run.end,
            Some(run) => run.start,
            None => pos,
        }
    }

    /// Where a caret inside marks (not at a side of them) should be.
    pub(crate) fn out_of_marks(&self, pos: usize) -> Option<usize> {
        let in_zone = self
            .zone(pos)
            .is_some_and(|zone| zone.start <= pos && pos < zone.end);
        let in_run = self
            .run_at(pos)
            .is_some_and(|run| run.start < pos && pos < run.end);
        (in_zone || in_run)
            .then(|| self.snap(pos, Move::Jump))
            .filter(|&to| to != pos)
    }

    /// Typing after a link or code does not go on in it.
    fn ends_link_or_code(&self, run: &Range<usize>) -> bool {
        self.spans().iter().any(|span| {
            matches!(span.kind, SpanKind::Link | SpanKind::Code | SpanKind::Image)
                && run.start <= span.content.end
                && span.content.end < run.end
                && span.outer.end <= run.end
        })
    }

    /// The position for a caret moved from `before` to `after`: past the
    /// marks in between, one visible step for a step.
    pub(crate) fn moved(&self, before: usize, after: usize, how: Move) -> usize {
        let to = self.snap(after, how);
        match how {
            Move::StepForward if to <= before && after > before => {
                let from = self.run_at(before).map_or(before, |run| run.end);
                self.snap(self.step_over(from), how)
            }
            Move::StepBack if to >= before && after < before => {
                if before <= self.content_start(before) {
                    return self
                        .previous_end(before)
                        .map_or(before, |end| self.snap(end, how));
                }
                let from = self.run_at(before).map_or(before, |run| run.start);
                self.snap(self.step_back(from), how)
            }
            _ => to,
        }
    }

    /// After the character (or line break) at `pos`.
    fn step_over(&self, pos: usize) -> usize {
        if self.text[pos..].starts_with("\r\n") {
            return pos + 2;
        }
        self.text[pos..]
            .chars()
            .next()
            .map_or(pos, |c| pos + c.len_utf8())
    }

    fn step_back(&self, pos: usize) -> usize {
        if self.text[..pos].ends_with("\r\n") {
            return pos - 2;
        }
        self.text[..pos]
            .chars()
            .next_back()
            .map_or(pos, |c| pos - c.len_utf8())
    }

    // ── Edits ───────────────────────────────────────────────────────────

    /// What `action` does with the selection `select`, or `None` when the
    /// editor's own way is right (no marks nearby).
    pub(crate) fn edit(
        &self,
        select: &Range<usize>,
        action: Action<'_>,
        eol: &str,
        pending: &Pending,
        resume: Option<&Resume>,
    ) -> Option<Outcome> {
        let below = self.lines_under(select.end);
        let done = self.edit_text(select, action, eol, pending, resume);
        if below.is_empty() {
            return done;
        }
        let done = done.unwrap_or_else(|| self.plain_edit(select, action, eol));
        Some(self.keep_lines_under(done, &below, eol))
    }

    /// What the editor itself does for `action`.
    pub(crate) fn plain_edit(
        &self,
        select: &Range<usize>,
        action: Action<'_>,
        eol: &str,
    ) -> Outcome {
        let pos = select.start;
        match action {
            Action::Insert(typed) => self.splice(select, typed),
            Action::Enter => match crate::list_continue::on_enter(self.text, pos) {
                Some(crate::list_continue::OnEnter::EndList(_)) if select.is_empty() => {
                    self.splice(&(self.line_start(pos)..pos), "")
                }
                _ => self.splice(select, &self.enter_text(pos, eol)),
            },
            _ if !select.is_empty() => self.splice(select, ""),
            Action::Backspace(_) => self.splice(&(self.step_back(pos)..pos), ""),
            Action::Delete(_) => self.splice(&(pos..self.step_over(pos)), ""),
        }
    }

    /// The rules and heading underlines on the three lines under `pos`:
    /// what they are can change with the text above them.
    fn lines_under(&self, pos: usize) -> Vec<(usize, Row)> {
        let mut found = Vec::new();
        let mut line = pos;
        for _ in 0..3 {
            let Some(next) = self.next_line(line) else {
                break;
            };
            line = next;
            let row = self.analysis.row(line);
            if matches!(row, Row::Rule | Row::Underline) {
                found.push((line, row));
            }
        }
        found
    }

    /// `done` with the lines `under` it still what they were: a rule gets
    /// an empty line above it again, the underline of a title that is gone
    /// goes too.
    fn keep_lines_under(&self, mut done: Outcome, under: &[(usize, Row)], eol: &str) -> Outcome {
        for &(line, row) in under {
            let Some(at) = done.text.len().checked_sub(self.text.len() - line) else {
                continue;
            };
            // Deleted, or joined with the line above.
            if at < done.select.end
                || !done.text.is_char_boundary(at)
                || done.text[at..] != self.text[line..]
                || (at > 0 && !done.text[..at].ends_with('\n'))
            {
                continue;
            }
            let now = analyze(&done.text).row(at);
            if now == row {
                continue;
            }
            if row == Row::Rule {
                done.text.insert_str(at, eol);
            } else {
                let end = done.text[at..]
                    .find('\n')
                    .map_or(done.text.len(), |length| at + length + 1);
                done.text.replace_range(at..end, "");
                if at == done.text.len() && done.text.ends_with('\n') && done.select.end < at {
                    let cut = at - 1;
                    done.text
                        .truncate(cut - usize::from(done.text[..cut].ends_with('\r')));
                }
                let end = done.text.len();
                done.select = done.select.start.min(end)..done.select.end.min(end);
            }
            // The lines further down moved.
            break;
        }
        done
    }

    fn edit_text(
        &self,
        select: &Range<usize>,
        action: Action<'_>,
        eol: &str,
        pending: &Pending,
        resume: Option<&Resume>,
    ) -> Option<Outcome> {
        if !select.is_empty() {
            return self.edit_selection(select, action, eol);
        }
        let pos = select.start;
        match action {
            Action::Insert(typed) => self.insert(pos, typed, eol, pending, resume),
            Action::Enter => self.enter(pos, eol),
            Action::Backspace(word) => self.backspace(pos, word),
            Action::Delete(word) => self.delete_forward(pos, word),
        }
    }

    fn edit_selection(
        &self,
        select: &Range<usize>,
        action: Action<'_>,
        eol: &str,
    ) -> Option<Outcome> {
        let plain = !self
            .hidden
            .iter()
            .any(|run| run.start <= select.end && select.start <= run.end);
        if plain && action != Action::Enter {
            return None;
        }
        let kinds = self.kinds_at(select.start);
        let removed = self.remove(select.clone());
        let caret = removed.select.start;
        let (Action::Insert(_) | Action::Enter) = action else {
            return Some(removed);
        };
        let analysis = analyze(&removed.text);
        let view = View::new(&removed.text, &analysis);
        // Text typed over a whole bold word is bold too.
        let mut pending = Pending {
            caret,
            kinds: Vec::new(),
        };
        if matches!(action, Action::Insert(_)) && removed.resume.is_none() {
            let now = view.kinds_at(caret);
            pending.kinds = kinds
                .into_iter()
                .filter(|kind| !mark_of(*kind).is_empty() && !now.contains(kind))
                .collect();
        }
        let caret_only = caret..caret;
        let done = view.edit(&caret_only, action, eol, &pending, removed.resume.as_ref());
        Some(done.unwrap_or_else(|| {
            let with = match action {
                Action::Insert(typed) => typed.to_owned(),
                _ => view.enter_text(caret, eol),
            };
            view.splice(&caret_only, &with)
        }))
    }

    /// Only the caret moves, to `caret`.
    fn unchanged(&self, caret: usize) -> Outcome {
        Outcome {
            text: self.text.to_owned(),
            select: caret..caret,
            ..Outcome::default()
        }
    }

    fn splice(&self, range: &Range<usize>, with: &str) -> Outcome {
        let mut text = self.text.to_owned();
        text.replace_range(range.clone(), with);
        let caret = range.start + with.len();
        Outcome {
            text,
            select: caret..caret,
            ..Outcome::default()
        }
    }

    /// Whether `outcome` shows what this text shows with `typed` at `pos`.
    fn adds(&self, outcome: &Outcome, pos: usize, typed: &str) -> bool {
        let before: Vec<_> = self
            .hidden
            .iter()
            .filter(|run| run.start < pos)
            .map(|run| run.start..run.end.min(pos))
            .collect();
        let after: Vec<_> = self
            .hidden
            .iter()
            .filter(|run| run.end > pos)
            .map(|run| run.start.max(pos) - pos..run.end - pos)
            .collect();
        let before = essence(&self.text[..pos], &before);
        let after = essence(&self.text[pos..], &after);
        let shown = essence_of(&outcome.text);
        let Some(middle) = shown
            .strip_prefix(before.as_str())
            .and_then(|rest| rest.strip_suffix(after.as_str()))
        else {
            return false;
        };
        // Pasted Markdown, or the next list marker, shows without its marks.
        middle == essence(typed, &[]) || middle == essence_of(typed) || {
            let with_text = format!("{}x", typed.trim_start());
            essence_of(&with_text).strip_suffix('x') == Some(middle)
        }
    }

    fn insert(
        &self,
        pos: usize,
        typed: &str,
        eol: &str,
        pending: &Pending,
        resume: Option<&Resume>,
    ) -> Option<Outcome> {
        // After a rule or a code block: on a new line.
        match self.analysis.row(pos) {
            Row::Text => {}
            Row::FenceOpen => {
                let (at, with) = self.next_line(pos).map_or_else(
                    || (self.line_end(pos), format!("{eol}{typed}")),
                    |next| (next, format!("{typed}{eol}")),
                );
                let mut done = self.splice(&(at..at), &with);
                if at == self.line_end(pos) {
                    return Some(done);
                }
                done.select = at + typed.len()..at + typed.len();
                return Some(done);
            }
            _ => {
                let end = self.line_end(pos);
                return Some(self.splice(&(end..end), &format!("{eol}{typed}")));
            }
        }
        let blank = typed.trim().is_empty();
        if blank && !pending.is_empty() && pending.caret == pos && !typed.contains('\n') {
            // A space: what ends here ends, what starts waits for a letter.
            let now = self.kinds_at(pos);
            let (off, on): (Vec<_>, Vec<_>) =
                pending.kinds.iter().partition(|kind| now.contains(kind));
            let mut done = if off.is_empty() {
                self.insert(pos, typed, eol, &Pending::default(), resume)
                    .unwrap_or_else(|| self.splice(&(pos..pos), typed))
            } else {
                self.insert_formatted(pos, typed, &off)
            };
            done.resume = None;
            done.pending = Pending {
                caret: done.select.start,
                kinds: on,
            };
            return Some(done);
        }
        if !blank && !pending.is_empty() && pending.caret == pos {
            return Some(self.insert_formatted(pos, typed, &pending.kinds));
        }
        if let Some(resume) = resume
            && resume.caret == pos
            && !blank
            && let Some(marks) = self.text.get(resume.marks.clone())
        {
            let spaces = &self.text[resume.marks.end..pos];
            let with = format!("{spaces}{typed}{marks}");
            let mut done = self.splice(&(resume.marks.start..pos), &with);
            let caret = done.select.start - marks.len();
            done.select = caret..caret;
            if self.adds(&done, pos, typed) {
                return Some(done);
            }
        }
        if let Some(resume) = resume
            && resume.caret == pos
            && blank
            && !typed.contains('\n')
        {
            let mut done = self.splice(&(pos..pos), typed);
            done.resume = Some(Resume {
                caret: done.select.start,
                marks: resume.marks.clone(),
            });
            return Some(done);
        }
        if !blank
            && !self.analysis.in_code_block(pos)
            && let Some(done) = self.insert_apart(pos, typed)
        {
            return Some(done);
        }
        let run = self.run_at(pos)?;
        let pos = match self.zone(pos) {
            // Never in front of the marks of a line.
            Some(zone) if pos < zone.end && self.line_start(pos) <= pos => zone.end,
            _ => pos,
        };
        let lowest = self
            .block_prefix(pos)
            .map_or(run.start, |prefix| prefix.end.max(run.start));
        let mut places: Vec<usize> = self
            .spans()
            .iter()
            .flat_map(|span| {
                [
                    span.outer.start,
                    span.content.start,
                    span.content.end,
                    span.outer.end,
                ]
            })
            .chain([lowest, run.end])
            .filter(|place| (lowest..=run.end).contains(place) && *place != pos)
            .collect();
        places.sort_by_key(|place| place.abs_diff(pos));
        places.dedup();
        let good = std::iter::once(pos)
            .chain(places)
            .find(|&place| self.adds(&self.splice(&(place..place), typed), place, typed));
        // (A sign may well mean something to Markdown by itself.)
        if good.is_none()
            && (typed.contains('\n')
                || typed
                    .chars()
                    .all(|c| c.is_alphanumeric() || c.is_whitespace()))
        {
            return Some(self.insert_plain(pos, typed));
        }
        let place = good.unwrap_or(pos);
        let mut done = self.splice(&(place..place), typed);
        if blank && place > pos && !typed.contains('\n') && self.closes_style(pos..place) {
            done.resume = Some(Resume {
                caret: done.select.start,
                marks: pos..place,
            });
        }
        Some(done)
    }

    /// Several lines pasted into formatted text, which does not reach over
    /// them, and a backtick typed into code.
    fn insert_apart(&self, pos: usize, typed: &str) -> Option<Outcome> {
        let inside: Vec<&Span> = self
            .spans()
            .iter()
            .filter(|span| span.content.start < pos && pos < span.content.end)
            .collect();
        if let Some(code) = inside.last().filter(|span| span.kind == SpanKind::Code)
            && typed.contains('`')
            && !typed.contains('\n')
        {
            let content = &code.content;
            let (left, right) = (&self.text[content.start..pos], &self.text[pos..content.end]);
            let inner = format!("{left}{typed}{right}");
            let longest = inner.split(|c| c != '`').map(str::len).max().unwrap_or(0);
            let marks = "`".repeat(longest + 1);
            let mut done = self.splice(&code.outer, &format!("{marks}{inner}{marks}"));
            let caret = code.outer.start + marks.len() + left.len() + typed.len();
            done.select = caret..caret;
            return Some(done);
        }
        if !typed.contains('\n') || inside.is_empty() {
            return None;
        }
        let (mut close, mut open) = (String::new(), String::new());
        for span in &inside {
            let (opening, closing) = self.marks_of(span);
            close.insert_str(0, closing);
            open.push_str(opening);
        }
        let (from, to) = self.blanks_around(pos);
        let (left, right) = (&self.text[from..pos], &self.text[pos..to]);
        let head = format!("{close}{left}{typed}");
        let mut done = self.splice(&(from..to), &format!("{head}{right}{open}"));
        done.select = from + head.len()..from + head.len();
        Some(if self.adds(&done, pos, typed) {
            done
        } else {
            self.insert_plain(pos, typed)
        })
    }

    /// Whether `marks` only end bold, italic or struck text.
    fn closes_style(&self, marks: Range<usize>) -> bool {
        let mut at = marks.start;
        while at < marks.end {
            let closing = self.spans().iter().find(|span| {
                span.content.end == at
                    && matches!(
                        span.kind,
                        SpanKind::Strong | SpanKind::Emphasis | SpanKind::Strike
                    )
            });
            match closing {
                Some(span) => at = span.outer.end,
                None => return false,
            }
        }
        at == marks.end
    }

    /// `typed` at `pos` with the formatting `toggled` there.
    fn insert_formatted(&self, pos: usize, typed: &str, toggled: &[SpanKind]) -> Outcome {
        let (mut off, mut on): (Vec<SpanKind>, Vec<SpanKind>) = (Vec::new(), Vec::new());
        for &kind in toggled {
            if self.kinds_at(pos).contains(&kind) {
                off.push(kind);
            } else {
                on.push(kind);
            }
        }
        let mut at = pos;
        // At an edge of what ends here: next to it, outside.
        for span in self.spans().iter().rev() {
            if off.contains(&span.kind) && span.content.start <= at && at <= span.content.end {
                if !self.shows(at..span.content.end) {
                    at = span.outer.end;
                } else if !self.shows(span.content.start..at) {
                    at = span.outer.start;
                }
            }
        }
        // In its middle: end it, and start it again after the new text.
        let inside: Vec<&Span> = self
            .spans()
            .iter()
            .filter(|span| span.content.start <= at && at <= span.content.end)
            .collect();
        let (mut before, mut after) = (String::new(), String::new());
        if let Some(first) = inside.iter().position(|span| off.contains(&span.kind)) {
            for span in &inside[first..] {
                let (open, close) = self.marks_of(span);
                before.insert_str(0, close);
                after.push_str(open);
                if !off.contains(&span.kind) {
                    on.push(span.kind);
                }
            }
        }
        on.sort_by_key(|kind| match kind {
            SpanKind::Strike => 0,
            SpanKind::Strong => 1,
            SpanKind::Emphasis => 2,
            _ => 3,
        });
        on.dedup();
        let open: String = on.iter().map(|&kind| mark_of(kind)).collect();
        let close: String = on.iter().rev().map(|&kind| mark_of(kind)).collect();
        // No mark next to a space: the ones around stay outside.
        let (from, to) = if before.is_empty() {
            (at, at)
        } else {
            self.blanks_around(at)
        };
        let (left, right) = (&self.text[from..at], &self.text[at..to]);
        let with = format!("{before}{left}{open}{typed}{close}{right}{after}");
        let mut done = self.splice(&(from..to), &with);
        let caret = from + before.len() + left.len() + open.len() + typed.len();
        done.select = caret..caret;
        if self.adds(&done, at, typed) {
            let analysis = analyze(&done.text);
            let now = View::new(&done.text, &analysis).kinds_at(caret - typed.len());
            if typed.trim().is_empty() || !off.iter().any(|kind| now.contains(kind)) {
                return done;
            }
        }
        self.insert(pos, typed, "\n", &Pending::default(), None)
            .unwrap_or_else(|| self.splice(&(pos..pos), typed))
    }

    /// The spaces around `at`, on its line.
    const fn blanks_around(&self, at: usize) -> (usize, usize) {
        let bytes = self.text.as_bytes();
        let (mut from, mut to) = (at, at);
        while from > 0 && is_blank(bytes[from - 1]) {
            from -= 1;
        }
        while to < bytes.len() && is_blank(bytes[to]) {
            to += 1;
        }
        (from, to)
    }

    /// The last way out: `typed` at `pos`, and the formatting there gone.
    fn insert_plain(&self, pos: usize, typed: &str) -> Outcome {
        let mut fates = vec![Fate::Keep; self.text.len()];
        let run = self.run_at(pos).unwrap_or(pos..pos);
        for span in self.spans() {
            if span.outer.start <= run.end && run.start <= span.outer.end {
                fates[span.outer.start..span.content.start].fill(Fate::Drop);
                fates[span.content.end..span.outer.end].fill(Fate::Drop);
            }
        }
        let mut done = self.rebuild(&fates, pos);
        let caret = done.select.start;
        done.text.insert_str(caret, typed);
        done.select = caret + typed.len()..caret + typed.len();
        done
    }

    fn marks_of(&self, span: &Span) -> (&'a str, &'a str) {
        (
            &self.text[span.outer.start..span.content.start],
            &self.text[span.content.end..span.outer.end],
        )
    }

    /// What Enter types at `pos`: a line break, with the next list marker.
    fn enter_text(&self, pos: usize, eol: &str) -> String {
        use crate::list_continue::{OnEnter, on_enter};
        match on_enter(self.text, pos) {
            Some(OnEnter::Type(typed)) => typed.replace('\n', eol),
            _ => eol.to_owned(),
        }
    }

    fn enter(&self, pos: usize, eol: &str) -> Option<Outcome> {
        use crate::list_continue::{OnEnter, on_enter};
        if self.analysis.row(pos) != Row::Text {
            let end = self.line_end(pos);
            return Some(self.splice(&(end..end), eol));
        }
        if self.analysis.in_code_block(pos) {
            return None;
        }
        let start = self.line_start(pos);
        if let Some(prefix) = self.block_prefix(pos) {
            if matches!(on_enter(self.text, pos), Some(OnEnter::EndList(_))) {
                return Some(self.splice(&(start..prefix.end), ""));
            }
            let at_start = pos <= self.content_start(pos);
            let heading = self.text[prefix.clone()].contains('#');
            if at_start && (heading || self.text[prefix].contains('>')) {
                // The title moves down, as a title.
                let mut done = self.splice(&(start..start), eol);
                done.select = pos + eol.len()..pos + eol.len();
                return Some(done);
            }
        }
        if let Some(next) = self.next_line(pos)
            && self.analysis.row(next) == Row::Underline
            && !self.shows(pos..self.line_end(pos))
        {
            // Under the title's line.
            let end = self.line_end(next);
            return Some(self.splice(&(end..end), eol));
        }
        let mut at = pos;
        for span in self.spans().iter().rev() {
            if span.content.start <= at && at <= span.content.end {
                if !self.shows(at..span.content.end) {
                    at = span.outer.end;
                } else if !self.shows(span.content.start..at) {
                    at = span.outer.start;
                }
            }
        }
        // Formatting around the caret ends on this line and starts again
        // on the next.
        let (mut close, mut open) = (String::new(), String::new());
        for span in self.spans() {
            if span.content.start < at && at < span.content.end {
                let (opening, closing) = self.marks_of(span);
                close.insert_str(0, closing);
                open.push_str(opening);
            }
        }
        if at == pos && close.is_empty() && self.run_at(pos).is_none() {
            return None;
        }
        let (from, to) = if close.is_empty() {
            (at, at)
        } else {
            self.blanks_around(at)
        };
        let blanks = &self.text[from..at];
        let typed = self.enter_text(at, eol);
        let with = format!("{close}{blanks}{typed}{open}");
        let done = self.splice(&(from..to), &with);
        if self.adds(&done, at, &typed) {
            return Some(done);
        }
        let done = self.splice(&(pos..pos), &typed);
        Some(if self.adds(&done, pos, &typed) {
            done
        } else {
            self.insert_plain(pos, &typed)
        })
    }

    fn backspace(&self, pos: usize, word: bool) -> Option<Outcome> {
        let start = self.line_start(pos);
        match self.analysis.row(pos) {
            Row::Text => {}
            Row::Rule | Row::Underline => {
                let from = self.previous_end(pos).unwrap_or(start);
                return Some(self.splice(&(from..self.line_end(pos)), ""));
            }
            _ => return Some(self.remove_fences(pos, pos)),
        }
        if pos <= self.content_start(pos) {
            // At the start of a title, item or quote: back to plain text.
            if let Some(prefix) = self.block_prefix(pos) {
                let mut done = self.splice(&prefix, "");
                let caret = prefix.start + pos.saturating_sub(prefix.end);
                done.select = caret..caret;
                return Some(done);
            }
            if pos > start && self.zone(pos).is_none() {
                return None;
            }
            let Some(end) = self.previous_end(pos) else {
                return Some(self.unchanged(pos));
            };
            return match self.analysis.row(end) {
                Row::Text => {
                    self.run_at(end).or_else(|| self.run_at(pos))?;
                    Some(self.remove(end..start))
                }
                Row::Rule => {
                    // The rule goes, its line stays.
                    let from = self.line_start(end);
                    let mut done = self.splice(&(from..start), "");
                    let caret = pos - (start - from);
                    done.select = caret..caret;
                    Some(done)
                }
                Row::FenceOpen => Some(self.remove_fences(end, pos)),
                _ => {
                    // Under a code block: into it.
                    let caret = self.snap(end, Move::Back);
                    Some(self.unchanged(caret))
                }
            };
        }
        let end = match self.run_at(pos) {
            Some(run) if run.start < pos => run.start,
            _ => pos,
        };
        let from = if word {
            let line = &self.text[self.content_start(pos).min(end)..end];
            let kept = line.trim_end_matches([' ', '\t']);
            let in_word = |c: char| c.is_alphanumeric() || c == '_';
            let rest = kept.trim_end_matches(in_word);
            let rest = if rest.len() == kept.len() {
                kept.trim_end_matches(|c: char| !in_word(c) && !c.is_whitespace())
            } else {
                rest
            };
            end - (line.len() - rest.len())
        } else {
            self.step_back(end)
        };
        self.remove_if_marked(from..end, pos)
    }

    fn delete_forward(&self, pos: usize, word: bool) -> Option<Outcome> {
        match self.analysis.row(pos) {
            Row::Text => {}
            Row::Rule | Row::Underline => {
                let from = self.line_start(pos);
                let to = self.next_line(pos).unwrap_or(self.text.len());
                return Some(self.splice(&(from..to), ""));
            }
            _ => return Some(self.remove_fences(pos, pos)),
        }
        let from = match self.run_at(pos) {
            Some(run) if run.end > pos => run.end,
            _ => pos,
        };
        if from >= self.line_end(pos) {
            let Some(next) = self.next_line(pos) else {
                return Some(self.unchanged(pos));
            };
            return match self.analysis.row(next) {
                Row::Text => {
                    self.zone(next).or_else(|| self.run_at(pos))?;
                    Some(self.remove(self.line_end(pos)..next))
                }
                Row::Rule | Row::Underline => {
                    let mut done = self.splice(&(self.line_end(pos)..self.line_end(next)), "");
                    done.select = pos..pos;
                    Some(done)
                }
                // Nothing to join with a code block.
                _ => Some(self.unchanged(pos)),
            };
        }
        let to = if word {
            let line = &self.text[from..self.line_end(pos)];
            let in_word = |c: char| c.is_alphanumeric() || c == '_';
            let rest = line.trim_start_matches(in_word);
            let rest = if rest.len() == line.len() {
                line.trim_start_matches(|c: char| !in_word(c) && !c.is_whitespace())
            } else {
                rest
            };
            from + line.len() - rest.trim_start_matches([' ', '\t']).len()
        } else {
            self.step_over(from)
        };
        self.remove_if_marked(from..to, pos)
    }

    /// Delete `range`, unless no mark is near it or the caret.
    fn remove_if_marked(&self, range: Range<usize>, pos: usize) -> Option<Outcome> {
        let near = self
            .hidden
            .iter()
            .any(|run| run.start <= range.end.max(pos) && range.start.min(pos) <= run.end);
        near.then(|| self.remove(range))
    }

    /// Turn the code block with a fence at `fence` into plain lines.
    fn remove_fences(&self, fence: usize, caret: usize) -> Outcome {
        let mut text = self.text.to_owned();
        let mut at = caret;
        if let Some((open, close)) = self.analysis.fence_pair(fence) {
            for start in close.into_iter().chain([open]) {
                let (from, to) = self.fence_line(start);
                text.replace_range(from..to, "");
                if at >= to {
                    at -= to - from;
                } else if at > from {
                    at = from;
                }
            }
        }
        Outcome {
            text,
            select: at..at,
            ..Outcome::default()
        }
    }

    /// The line at `start` with a line break.
    fn fence_line(&self, start: usize) -> (usize, usize) {
        self.next_line(start).map_or_else(
            || (self.previous_end(start).unwrap_or(start), self.text.len()),
            |next| (start, next),
        )
    }

    /// Delete the visible text in `range`, with the marks that have
    /// nothing left to format.
    pub(crate) fn remove(&self, range: Range<usize>) -> Outcome {
        let start = range.start;
        // The marks next to what goes count as next to each other.
        let caret_start = self.run_at(start).map_or(start, |run| run.start.min(start));
        let caret_end = self
            .run_at(range.end)
            .map_or(range.end, |run| run.end.max(range.end));
        let mut fates = vec![Fate::Keep; self.text.len()];
        fates[range.clone()].fill(Fate::Drop);
        for span in self.spans() {
            let content = &span.content;
            let (open, close) = (span.outer.start..content.start, content.end..span.outer.end);
            let inside = content.start < range.end && range.start < content.end;
            let covered = range.start <= span.outer.start && span.outer.end <= range.end;
            let left = content.start..content.end.min(range.start).max(content.start);
            let right = content.start.max(range.end).min(content.end)..content.end;
            if covered || (inside && !self.shows(left) && !self.shows(right)) {
                fates[open].fill(Fate::Drop);
                fates[close].fill(Fate::Drop);
            } else if inside {
                fates[open].fill(Fate::Open);
                fates[close].fill(Fate::Close);
            } else {
                for byte in open.chain(close) {
                    if fates[byte] == Fate::Drop {
                        fates[byte] = Fate::Keep;
                    }
                }
            }
        }
        // The `\` of an escaped character goes with it.
        let bytes = self.text.as_bytes();
        for at in range.clone() {
            if at > 0
                && bytes[at - 1] == b'\\'
                && self.hidden.iter().any(|run| run.contains(&(at - 1)))
            {
                fates[at - 1] = Fate::Drop;
            }
        }
        self.join_lines(&range, &mut fates);
        let done = self.rebuild(&fates, range.start);
        let wanted = {
            let mut hidden: Vec<_> = self.hidden.clone();
            hidden.push(range);
            hidden.sort_by_key(|run| run.start);
            let mut merged: Vec<Range<usize>> = Vec::new();
            for run in hidden {
                match merged.last_mut() {
                    Some(last) if run.start <= last.end => last.end = last.end.max(run.end),
                    _ => merged.push(run),
                }
            }
            essence(self.text, &merged)
        };
        if essence_of(&done.text) == wanted {
            return settled(done);
        }
        // Two bold words now side by side (`**a****b**`) are one.
        let gone = |fates: &[Fate], range: Range<usize>| {
            fates[range].iter().all(|&fate| fate == Fate::Drop)
        };
        let near = |span: &Span| span.outer.start <= caret_end && caret_start <= span.outer.end;
        let mut joined = fates.clone();
        for left in self.spans() {
            for right in self.spans() {
                if left.kind == right.kind
                    && (left.outer.end..).contains(&right.outer.start)
                    && near(left)
                    && near(right)
                    && gone(&fates, left.outer.end..right.outer.start)
                {
                    joined[left.content.end..left.outer.end].fill(Fate::Drop);
                    joined[right.outer.start..right.content.start].fill(Fate::Drop);
                }
            }
        }
        let merged = self.rebuild(&joined, start);
        if essence_of(&merged.text) == wanted {
            return settled(merged);
        }
        // The formatting cannot stand: better none than stray marks.
        let mut plain = fates;
        for span in self.spans().iter().filter(|span| near(span)) {
            plain[span.outer.start..span.content.start].fill(Fate::Drop);
            plain[span.content.end..span.outer.end].fill(Fate::Drop);
        }
        let plain = self.rebuild(&plain, start);
        if essence_of(&plain.text) == wanted {
            plain
        } else {
            settled(done)
        }
    }

    /// The marks of the lines that deleting `range` joins or removes.
    fn join_lines(&self, range: &Range<usize>, fates: &mut [Fate]) {
        let last = self.line_start(range.end);
        if last <= range.start && !self.text[range.clone()].contains('\n') {
            return;
        }
        let first_start = self.line_start(range.start);
        let whole_first = range.start <= self.content_start(range.start);
        let whole_last = range.end <= self.content_start(range.end);
        // Whole lines deleted: the line after them stays what it is.
        let keep_last = whole_first && whole_last && range.end > last.saturating_sub(1);
        let mut line = first_start;
        while let Some(next) = self.next_line(line) {
            if line == first_start
                && keep_last
                && first_start < last
                && let Some(prefix) = self.block_prefix(line)
            {
                fates[prefix].fill(Fate::Drop);
            }
            if next > range.end {
                break;
            }
            line = next;
            if let Some(prefix) = self.block_prefix(line) {
                let fate = if line == last && keep_last {
                    Fate::Keep
                } else {
                    Fate::Drop
                };
                fates[prefix].fill(fate);
            }
        }
        // A fence deleted alone would leave the other one open.
        let mut line = first_start;
        loop {
            let row = self.analysis.row(line);
            if matches!(row, Row::FenceOpen | Row::FenceClose)
                && line >= first_start
                && line < range.end
                && self.line_end(line) > range.start
                && let Some((open, close)) = self.analysis.fence_pair(line)
            {
                for start in close.into_iter().chain([open]) {
                    let (from, to) = self.fence_line(start);
                    if from >= range.end || to <= range.start {
                        fates[from..to].fill(Fate::Drop);
                    } else {
                        fates[start..self.line_end(start)].fill(Fate::Drop);
                    }
                }
            }
            match self.next_line(line) {
                Some(next) if next < range.end => line = next,
                _ => break,
            }
        }
    }

    /// The text with `fates` carried out; the caret is where `caret` was.
    fn rebuild(&self, fates: &[Fate], caret: usize) -> Outcome {
        let mut out = String::with_capacity(self.text.len());
        let mut new_caret = None;
        let mut resume: Option<Range<usize>> = None;
        // Where the last opening marks were put, until text follows them.
        let mut opened: Option<usize> = None;
        let mut at = 0;
        while at < self.text.len() {
            if at == caret {
                new_caret = Some(out.len());
            }
            let fate = fates[at];
            let mut end = at + 1;
            while end < self.text.len() && fates[end] == fate && end != caret {
                end += 1;
            }
            let piece = &self.text[at..end];
            match fate {
                Fate::Drop => {}
                Fate::Keep => {
                    let mut rest = piece;
                    if let Some(place) = opened {
                        rest = piece.trim_start_matches([' ', '\t']);
                        let blanks = &piece[..piece.len() - rest.len()];
                        out.insert_str(place, blanks);
                        match &mut new_caret {
                            Some(c) if *c > place => *c = place,
                            _ => {}
                        }
                        opened = rest.is_empty().then_some(place + blanks.len());
                    }
                    out.push_str(rest);
                }
                Fate::Open => {
                    opened.get_or_insert(out.len());
                    out.push_str(piece);
                }
                Fate::Close => {
                    let blanks = out.bytes().rev().take_while(|&byte| is_blank(byte)).count();
                    let place = out.len() - blanks;
                    out.insert_str(place, piece);
                    if let Some(c) = &mut new_caret
                        && *c > place
                    {
                        *c += piece.len();
                        let marks = resume.get_or_insert(place..place);
                        marks.end = place + piece.len();
                    }
                }
            }
            at = end;
        }
        let caret = new_caret.unwrap_or(out.len());
        let resume = resume
            .filter(|marks| marks.end < caret)
            .map(|marks| Resume { caret, marks });
        Outcome {
            text: out,
            select: caret..caret,
            resume,
            ..Outcome::default()
        }
    }

    // ── Formatting ──────────────────────────────────────────────────────

    /// The selection without the marks at its ends.
    fn trimmed(&self, select: &Range<usize>) -> Range<usize> {
        let start = match self.run_at(select.start) {
            Some(run) => run.end,
            None => select.start,
        };
        let end = match self.run_at(select.end) {
            Some(run) if run.start >= start => run.start,
            _ => select.end,
        };
        start.min(end)..end
    }

    /// Switch `kind` on, or off when all of the selection has it.  `None`
    /// when it cannot be done without marks showing.
    pub(crate) fn toggle(&self, select: &Range<usize>, kind: SpanKind) -> Option<Outcome> {
        let select = self.trimmed(select);
        let bytes = self.text.as_bytes();
        // Line by line, without the spaces around.
        let mut parts: Vec<Range<usize>> = Vec::new();
        let mut line = self.line_start(select.start);
        loop {
            let content = self
                .block_prefix(line)
                .map_or_else(|| line, |prefix| prefix.end);
            let mut from = content.max(select.start);
            let mut to = self.line_end(line).min(select.end);
            while from < to && is_blank(bytes[from]) {
                from += 1;
            }
            while from < to && is_blank(bytes[to - 1]) {
                to -= 1;
            }
            let plain = self.analysis.row(line) == Row::Text && !self.analysis.in_code_block(line);
            if from < to && plain && self.shows(from..to) {
                parts.push(from..to);
            }
            match self.next_line(line) {
                Some(next) if next < select.end => line = next,
                _ => break,
            }
        }
        if parts.is_empty() {
            return None;
        }
        let of_kind: Vec<&Span> = self.spans().iter().filter(|s| s.kind == kind).collect();
        let formatted = |part: &Range<usize>| {
            part.clone().all(|at| {
                is_blank(bytes[at])
                    || self.hidden.iter().any(|run| run.contains(&at))
                    || of_kind.iter().any(|span| span.content.contains(&at))
            })
        };
        let off = parts.iter().all(formatted);
        let mark = mark_of(kind);
        // (range replaced, its text), and the selection's new ends.
        let mut changes: Vec<(Range<usize>, &str)> = Vec::new();
        for part in &parts {
            let mut area = part.clone();
            let hit: Vec<_> = of_kind
                .iter()
                .filter(|span| span.content.start < part.end && part.start < span.content.end)
                .collect();
            for span in &hit {
                changes.push((span.outer.start..span.content.start, ""));
                changes.push((span.content.end..span.outer.end, ""));
                area.start = area.start.min(span.outer.start);
                area.end = area.end.max(span.outer.end);
            }
            if off {
                for span in &hit {
                    if self.shows(span.content.start..part.start.max(span.content.start)) {
                        let mut end = part.start;
                        while end > span.content.start && is_blank(bytes[end - 1]) {
                            end -= 1;
                        }
                        changes.push((span.content.start..span.content.start, mark));
                        changes.push((end..end, mark));
                    }
                    if self.shows(part.end.min(span.content.end)..span.content.end) {
                        let mut start = part.end;
                        while start < span.content.end && is_blank(bytes[start]) {
                            start += 1;
                        }
                        changes.push((start..start, mark));
                        changes.push((span.content.end..span.content.end, mark));
                    }
                }
            } else {
                // Around what it would cut in two.
                loop {
                    let old = area.clone();
                    for span in self.spans() {
                        let outer = &span.outer;
                        let cuts = outer.start < area.end
                            && area.start < outer.end
                            && !(span.content.start <= area.start && area.end <= span.content.end);
                        if cuts && span.kind != kind {
                            area.start = area.start.min(outer.start);
                            area.end = area.end.max(outer.end);
                        }
                    }
                    if area == old {
                        break;
                    }
                }
                changes.push((area.start..area.start, mark));
                changes.push((area.end..area.end, mark));
            }
        }
        let first = parts.first().map_or(select.start, |part| part.start);
        let last = parts.last().map_or(select.end, |part| part.end);
        let done = self.change(changes, first..last);
        (essence_of(&done.text) == essence(self.text, &self.hidden)).then_some(done)
    }

    /// The text with `changes` (not overlapping) made, and `select` in it.
    fn change(&self, mut changes: Vec<(Range<usize>, &str)>, select: Range<usize>) -> Outcome {
        changes.sort_by_key(|(range, _)| (range.start, range.end));
        let mut text = String::with_capacity(self.text.len() + 8);
        let (mut at, mut start, mut end) = (0, None, None);
        for (range, with) in &changes {
            if range.start > select.start
                || (range.start == select.start && range.end > range.start)
            {
                start.get_or_insert_with(|| text.len() + select.start.max(at) - at);
            }
            if range.start >= select.end {
                end.get_or_insert_with(|| text.len() + select.end.max(at) - at);
            }
            text.push_str(&self.text[at..range.start.max(at)]);
            text.push_str(with);
            at = range.end.max(at);
        }
        let start = start.unwrap_or_else(|| text.len() + select.start.max(at) - at);
        let end = end.unwrap_or_else(|| text.len() + select.end.max(at) - at);
        text.push_str(&self.text[at..]);
        Outcome {
            text,
            select: start..end.max(start),
            ..Outcome::default()
        }
    }

    /// A link named `label` (Markdown) to `address`, with what else the old
    /// link had after its address (`rest`, a title), in place of `range`.
    pub(crate) fn link(
        &self,
        range: &Range<usize>,
        label: &str,
        address: &str,
        rest: &str,
    ) -> Outcome {
        let address = address.trim();
        let plain = address
            .chars()
            .all(|c| !c.is_whitespace() && !matches!(c, '(' | ')' | '<' | '>'));
        let address = if plain {
            address.to_owned()
        } else {
            let escaped = address.replace('<', "%3C").replace('>', "%3E");
            format!("<{}>", escaped.replace(['\r', '\n'], ""))
        };
        self.splice(range, &format!("[{label}]({address}{rest})"))
    }

    /// Whether `done` shows `label` in place of `range`, and nothing else
    /// changed.
    pub(crate) fn link_is_clean(&self, range: &Range<usize>, label: &str, done: &Outcome) -> bool {
        let before = self.visible(0..range.start);
        let after = self.visible(range.end..self.text.len());
        essence_of(&done.text) == essence(&format!("{before}{label}{after}"), &[])
    }

    /// What a link over `select` takes in: whole formatted words, without
    /// the spaces around; `None` over several lines or in code.
    pub(crate) fn link_range(&self, select: &Range<usize>) -> Option<Range<usize>> {
        let at = select.start;
        if self.analysis.in_code_block(at) || self.analysis.row(at) != Row::Text {
            return None;
        }
        if select.is_empty() {
            return Some(select.clone());
        }
        let mut range = self.trimmed(select);
        if self.text[range.clone()].contains('\n') {
            return None;
        }
        loop {
            let old = range.clone();
            for span in self.spans() {
                let (outer, content) = (&span.outer, &span.content);
                let apart = outer.end <= range.start || range.end <= outer.start;
                let around = span.kind != SpanKind::Code
                    && content.start <= range.start
                    && range.end <= content.end
                    && !(content.start == range.start && content.end == range.end);
                if !apart && !around {
                    range.start = range.start.min(outer.start);
                    range.end = range.end.max(outer.end);
                }
            }
            if range == old {
                break;
            }
        }
        let text = &self.text[range.clone()];
        let start = range.start + text.len() - text.trim_start().len();
        Some(start..start + text.trim().len())
    }

    /// The text one sees in `range`.
    pub(crate) fn visible(&self, range: Range<usize>) -> String {
        self.text[range.clone()]
            .char_indices()
            .filter(|(at, _)| {
                let at = range.start + at;
                !self.hidden.iter().any(|run| run.contains(&at))
            })
            .map(|(_, c)| c)
            .collect()
    }
}

/// `text` as the text of a link, its own signs kept from meaning anything.
pub(crate) fn escape_label(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\r' | '\n' => out.push(' '),
            '\\' | '[' | ']' | '*' | '_' | '`' | '~' | '<' => out.extend(['\\', c]),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
#[path = "hidden_marks_tests.rs"]
mod tests;
