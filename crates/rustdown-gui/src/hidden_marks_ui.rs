//! The editor with the Markdown marks always hidden (View → Markdown
//! marks off): hands keys to [`hidden_marks`](crate::hidden_marks) before
//! the editor reads them, keeps the caret out of the marks, and the link
//! dialog that stands in for typing `[text](address)`.

use std::{ops::Range, sync::Arc};

use eframe::egui::{
    self, Event, Key,
    text::{CCursor, CCursorRange},
};

use crate::{
    RustdownApp,
    edit_ops::{byte_to_char, char_to_byte},
    hidden_marks::{Action, Move, Outcome, Pending, Resume, View},
    live_format::SpanKind,
    md_commands::MdCommand,
    tab::TabId,
};

const ADDRESS_ID: &str = "link_address_input";

/// What the last edit leaves for the next one, in the tab it was made in.
#[derive(Debug, Default)]
pub(crate) struct HiddenMarksState {
    tab: Option<TabId>,
    seq: u64,
    pending: Pending,
    resume: Option<Resume>,
}

/// State of the open link dialog.
#[derive(Debug)]
pub(crate) struct LinkDialog {
    tab: TabId,
    /// Bytes replaced by the link, in the text as it was at `seq`.
    range: Range<usize>,
    seq: u64,
    pub(crate) label: String,
    pub(crate) address: String,
    /// Changing a link that is there.
    existing: bool,
    focus: bool,
}

/// The edit `event` asks for.
fn action_of(event: &Event) -> Option<Action<'_>> {
    match event {
        Event::Text(typed) | Event::Paste(typed) if !typed.is_empty() => {
            Some(Action::Insert(typed))
        }
        // Gone with the selection; see `hidden_mark_keys` for the copy.
        Event::Cut => Some(Action::Delete(false)),
        Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } => match key {
            Key::Enter if modifiers.is_none() || modifiers.shift_only() => Some(Action::Enter),
            Key::Backspace if !modifiers.alt => Some(Action::Backspace(modifiers.command)),
            Key::Delete if !modifiers.alt && !modifiers.shift => {
                Some(Action::Delete(modifiers.command))
            }
            _ => None,
        },
        _ => None,
    }
}

const fn kind_of(cmd: MdCommand) -> Option<SpanKind> {
    Some(match cmd {
        MdCommand::Bold => SpanKind::Strong,
        MdCommand::Italic => SpanKind::Emphasis,
        MdCommand::Strikethrough => SpanKind::Strike,
        MdCommand::InlineCode => SpanKind::Code,
        _ => return None,
    })
}

/// How this frame's keys move the caret.
pub(crate) fn caret_move(ui: &egui::Ui) -> Move {
    ui.input(|input| {
        let pressed = |key| input.key_pressed(key);
        if pressed(Key::ArrowRight) {
            Move::StepForward
        } else if pressed(Key::ArrowLeft) {
            Move::StepBack
        } else if [Key::ArrowDown, Key::PageDown, Key::End]
            .into_iter()
            .any(pressed)
        {
            Move::Forward
        } else if [Key::ArrowUp, Key::PageUp, Key::Home]
            .into_iter()
            .any(pressed)
        {
            Move::Back
        } else {
            Move::Jump
        }
    })
}

/// The caret or selection `range` (chars), moved there from `before`, out
/// of the hidden marks.
pub(crate) fn place_caret(
    view: &View<'_>,
    text: &str,
    range: CCursorRange,
    before: Option<CCursorRange>,
    how: Move,
) -> CCursorRange {
    let to = char_to_byte(text, range.primary.index);
    // Collapsing a selection with an arrow is a jump to its end.
    let collapsed = range.is_empty() && before.is_some_and(|before| !before.is_empty());
    let placed = match before {
        Some(before) if !collapsed => view.moved(char_to_byte(text, before.primary.index), to, how),
        _ => view.snap(to, how),
    };
    let primary = CCursor::new(byte_to_char(text, placed));
    let mut placed = range;
    if range.is_empty() {
        placed = CCursorRange::one(primary);
    } else {
        placed.primary = primary;
    }
    placed
}

impl RustdownApp {
    /// Whether the editor hides the marks on the caret's line too.
    pub(crate) fn marks_hidden(&self) -> bool {
        !self.show_marks && self.formatted_view()
    }

    fn selected_bytes(&self, ctx: &egui::Context) -> Range<usize> {
        let chars = self.editor_selection(ctx);
        let text = self.tab().doc.text.as_str();
        char_to_byte(text, chars.start)..char_to_byte(text, chars.end)
    }

    /// Whether the selection is in a table or diagram, which shows its
    /// source then.
    fn in_shown_block(&mut self, chars: &Range<usize>) -> bool {
        self.tab_mut()
            .doc
            .formatted_analysis()
            .block_reveal(chars.start, chars.end)
            .is_some()
    }

    /// What the last edit left for the caret where it is now.
    fn take_hidden_state(&mut self) -> (Pending, Option<Resume>) {
        let state = std::mem::take(&mut self.hidden_marks);
        let tab = self.tab();
        if state.tab == Some(tab.id) && state.seq == tab.doc.edit_seq {
            (state.pending, state.resume)
        } else {
            (Pending::default(), None)
        }
    }

    fn keep_hidden_state(&mut self, pending: Pending, resume: Option<Resume>) {
        self.hidden_marks = HiddenMarksState {
            tab: Some(self.tab().id),
            seq: self.tab().doc.edit_seq,
            pending,
            resume,
        };
    }

    /// Make `done` of the active tab's text, as one undoable edit.
    fn apply_outcome(&mut self, ctx: &egui::Context, done: Outcome) {
        let old = Arc::clone(&self.tab().doc.text);
        let (old, new) = (old.as_str(), done.text.as_str());
        if old == new {
            let id = self.tab().editor_id();
            let mut state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
            state.cursor.set_char_range(Some(CCursorRange::two(
                CCursor::new(byte_to_char(new, done.select.start)),
                CCursor::new(byte_to_char(new, done.select.end)),
            )));
            state.store(ctx, id);
        } else {
            let mut start = old
                .bytes()
                .zip(new.bytes())
                .take_while(|(a, b)| a == b)
                .count();
            while !old.is_char_boundary(start) || !new.is_char_boundary(start) {
                start -= 1;
            }
            let most = old.len().min(new.len()) - start;
            let mut same = old
                .bytes()
                .rev()
                .zip(new.bytes().rev())
                .take(most)
                .take_while(|(a, b)| a == b)
                .count();
            while !old.is_char_boundary(old.len() - same) || !new.is_char_boundary(new.len() - same)
            {
                same -= 1;
            }
            let with = &new[start..new.len() - same];
            self.replace_text_undoable(ctx, start..old.len() - same, with, done.select);
        }
        self.keep_hidden_state(done.pending, done.resume);
    }

    /// A caret put inside hidden marks by anything but the mouse and keys
    /// (Go to line, undo, a file just opened) goes next to them.
    pub(crate) fn caret_out_of_marks(&mut self, ctx: &egui::Context) {
        let id = self.tab().editor_id();
        let Some(mut state) = egui::TextEdit::load_state(ctx, id) else {
            return;
        };
        let Some(range) = state.cursor.char_range().filter(CCursorRange::is_empty) else {
            return;
        };
        let text = Arc::clone(&self.tab().doc.text);
        let at = char_to_byte(&text, range.primary.index);
        let analysis = self.tab_mut().doc.formatted_analysis();
        let Some(to) = View::new(&text, analysis).out_of_marks(at) else {
            return;
        };
        let caret = CCursor::new(byte_to_char(&text, to));
        state.cursor.set_char_range(Some(CCursorRange::one(caret)));
        state.store(ctx, id);
    }

    /// Before the editor reads this frame's input: do the edits that touch
    /// hidden marks here, and take their events away.
    pub(crate) fn hidden_mark_keys(&mut self, ui: &egui::Ui) {
        let ctx = ui.ctx().clone();
        let events = ui.input(|input| input.events.clone());
        let mut handled = vec![false; events.len()];
        let mut done_any = false;
        for (index, event) in events.iter().enumerate() {
            let Some(action) = action_of(event) else {
                continue;
            };
            let chars = self.editor_selection(&ctx);
            if (matches!(event, Event::Cut) && chars.is_empty()) || self.in_shown_block(&chars) {
                break;
            }
            let select = self.selected_bytes(&ctx);
            let eol = self.tab().doc.line_ending.as_str();
            // Pasted line breaks become the document's, as the editor does.
            let pasted = match action {
                Action::Insert(typed) => typed.replace("\r\n", "\n").replace('\n', eol),
                _ => String::new(),
            };
            let action = match action {
                Action::Insert(_) => Action::Insert(&pasted),
                other => other,
            };
            let (pending, resume) = self.take_hidden_state();
            let text = Arc::clone(&self.tab().doc.text);
            let outcome = {
                let analysis = self.tab_mut().doc.formatted_analysis();
                View::new(&text, analysis).edit(&select, action, eol, &pending, resume.as_ref())
            };
            let Some(outcome) = outcome else {
                break;
            };
            if matches!(event, Event::Cut) {
                ctx.copy_text(text[select].to_owned());
            }
            self.apply_outcome(&ctx, outcome);
            self.editor_ops.scroll_to_caret = true;
            handled[index] = true;
            done_any = true;
        }
        if done_any {
            let mut index = 0;
            ui.input_mut(|input| {
                input.events.retain(|_| {
                    index += 1;
                    !handled.get(index - 1).copied().unwrap_or(false)
                });
            });
            ctx.request_repaint();
        }
    }

    /// The formatting command `cmd` with the marks hidden.  Whether it was
    /// done here.
    pub(crate) fn format_hidden(&mut self, cmd: MdCommand, ctx: &egui::Context) -> bool {
        let chars = self.editor_selection(ctx);
        if !self.marks_hidden() || self.in_shown_block(&chars) {
            return false;
        }
        if cmd == MdCommand::Link {
            self.open_link_dialog(ctx);
            return true;
        }
        let Some(kind) = kind_of(cmd) else {
            return false;
        };
        let select = self.selected_bytes(ctx);
        if select.is_empty() {
            let (mut pending, resume) = self.take_hidden_state();
            // Bold after a space typed at its end: off, not on.
            let text = self.tab().doc.text.as_str();
            if !resume.is_some_and(|resume| resume.ends(text, kind)) {
                pending.toggle(select.start, kind);
            }
            self.keep_hidden_state(pending, None);
        } else {
            let text = Arc::clone(&self.tab().doc.text);
            let outcome = {
                let analysis = self.tab_mut().doc.formatted_analysis();
                View::new(&text, analysis).toggle(&select, kind)
            };
            if let Some(outcome) = outcome {
                self.apply_outcome(ctx, outcome);
            }
        }
        let id = self.tab().editor_id();
        ctx.memory_mut(|memory| memory.request_focus(id));
        self.focus_editor = true;
        true
    }

    // ── Links ───────────────────────────────────────────────────────────

    pub(crate) fn open_link_dialog(&mut self, ctx: &egui::Context) {
        let select = self.selected_bytes(ctx);
        let text = Arc::clone(&self.tab().doc.text);
        let (tab, seq) = (self.tab().id, self.tab().doc.edit_seq);
        let analysis = self.tab_mut().doc.formatted_analysis();
        let view = View::new(&text, analysis);
        let dialog = if let Some(link) = view.link_at(&select) {
            let target = &text[link.content.end..link.outer.end];
            let address = target
                .strip_prefix("](")
                .and_then(|rest| rest.strip_suffix(')'))
                .map_or("", str::trim);
            let address = address
                .strip_prefix('<')
                .and_then(|rest| rest.strip_suffix('>'))
                .unwrap_or(address);
            LinkDialog {
                tab,
                seq,
                range: link.outer.clone(),
                label: view.visible(link.content.clone()),
                address: if address.is_empty() {
                    text[link.content.clone()].to_owned()
                } else {
                    address.to_owned()
                },
                existing: true,
                focus: true,
            }
        } else {
            let range = view.link_range(&select);
            let label = view.visible(range.clone());
            let trimmed = label.trim();
            let is_address = !trimmed.contains(char::is_whitespace)
                && (trimmed.contains("://") || trimmed.starts_with("www."));
            LinkDialog {
                tab,
                seq,
                range,
                address: if is_address {
                    trimmed.to_owned()
                } else {
                    String::new()
                },
                label,
                existing: false,
                focus: true,
            }
        };
        self.link_dialog = Some(dialog);
    }

    /// The link dialog: text, address, and for a link that is there, a way
    /// to remove it.
    pub(crate) fn show_link_dialog(&mut self, ctx: &egui::Context) {
        use crate::dialog::Role;
        let Some(mut dialog) = self.link_dialog.take() else {
            return;
        };
        if self.tab().id != dialog.tab || self.tab().doc.edit_seq != dialog.seq {
            // The text changed under it (a reload).
            return;
        }
        let mut submit = false;
        let mut buttons = vec![("OK", Role::Primary)];
        if dialog.existing {
            buttons.push(("Remove link", Role::Secondary));
        }
        buttons.push(("Cancel", Role::Secondary));
        let cancel = buttons.len() - 1;
        let title = if dialog.existing {
            "Edit link"
        } else {
            "Insert link"
        };
        let answer = crate::dialog::show(
            ctx,
            "link_dialog",
            title,
            |ui| {
                let mut enter = false;
                ui.label("Text:");
                let label = egui::TextEdit::singleline(&mut dialog.label)
                    .id(egui::Id::new("link_label_input"))
                    .desired_width(f32::INFINITY);
                enter |= ui.add(label).lost_focus();
                ui.label("Address:");
                let address = egui::TextEdit::singleline(&mut dialog.address)
                    .id(egui::Id::new(ADDRESS_ID))
                    .hint_text("https://…")
                    .desired_width(f32::INFINITY);
                let address = ui.add(address);
                if std::mem::take(&mut dialog.focus) {
                    address.request_focus();
                }
                enter |= address.lost_focus();
                submit = enter && ui.input(|input| input.key_pressed(Key::Enter));
            },
            &buttons,
            Some(cancel),
        );
        submit |= answer == Some(0);
        if submit {
            if dialog.address.trim().is_empty() {
                dialog.focus = true;
                self.link_dialog = Some(dialog);
                return;
            }
            let text = Arc::clone(&self.tab().doc.text);
            let label = if dialog.label.trim().is_empty() {
                dialog.address.trim()
            } else {
                dialog.label.as_str()
            };
            let outcome = {
                let analysis = self.tab_mut().doc.formatted_analysis();
                View::new(&text, analysis).link(&dialog.range, label, &dialog.address)
            };
            self.apply_outcome(ctx, outcome);
            self.focus_editor = true;
        } else if answer == Some(cancel) {
            self.focus_editor = true;
        } else if answer == Some(1) {
            let label = dialog.label.clone();
            let end = dialog.range.start + label.len();
            self.replace_text_undoable(ctx, dialog.range, &label, end..end);
            self.focus_editor = true;
        } else {
            self.link_dialog = Some(dialog);
        }
    }

    // ── Mouse wheel ─────────────────────────────────────────────────────

    /// Scroll by the lines of Settings → Scroll speed, or Windows' own
    /// setting.
    pub(crate) fn apply_wheel_lines(&self, ctx: &egui::Context) {
        let lines = if self.wheel_lines == 0 {
            crate::windows_integration::wheel_scroll_lines()
        } else {
            self.wheel_lines
        };
        crate::ui_style::set_wheel_lines(ctx, lines);
    }
}
