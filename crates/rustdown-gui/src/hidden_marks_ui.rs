//! The editor with the Markdown marks always hidden (View → Markdown
//! marks off): hands keys to [`hidden_marks`](crate::hidden_marks) before
//! the editor reads them, keeps the caret out of the marks, and the link
//! dialog that stands in for typing `[text](address)`.

use crate::lang::tr;
use std::{ops::Range, sync::Arc};

use eframe::egui::{
    self, Event, Key,
    text::{CCursor, CCursorRange},
};

use crate::{
    RustdownApp,
    edit_ops::{byte_to_char, char_to_byte},
    hidden_marks::{Action, Move, Outcome, Pending, Resume, View, escape_label},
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
    /// The link's text as it is in the document, for a text left as it is.
    source: String,
    shown: String,
    /// What follows the address (a title), and the address now.
    rest: String,
    target: String,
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

/// What a link's source has after its address: ` "title"`.
fn title_of(tail: &str) -> String {
    let Some(inside) = tail
        .strip_prefix("](")
        .and_then(|rest| rest.strip_suffix(')'))
    else {
        return String::new();
    };
    let inside = inside.trim_start();
    let end = if inside.starts_with('<') {
        inside.find('>').map(|at| at + 1)
    } else {
        inside.find(char::is_whitespace)
    };
    end.map_or_else(String::new, |end| inside[end..].trim_end().to_owned())
}

/// `select` without the punctuation at its ends.
fn without_signs(text: &str, select: &Range<usize>) -> Range<usize> {
    let selected = &text[select.clone()];
    let start = selected.trim_start_matches(|c: char| !c.is_alphanumeric());
    let from = select.end - start.len();
    let inside = start.trim_end_matches(|c: char| !c.is_alphanumeric());
    from..from + inside.len()
}

/// Whether `event` moves the caret or changes the text in the editor's own
/// way, so that edits after it have to wait for it.
const fn moves_caret(event: &Event) -> bool {
    match event {
        Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } => {
            matches!(
                key,
                Key::ArrowLeft
                    | Key::ArrowRight
                    | Key::ArrowUp
                    | Key::ArrowDown
                    | Key::Home
                    | Key::End
                    | Key::PageUp
                    | Key::PageDown
                    | Key::Tab
            ) || (modifiers.command && matches!(key, Key::A | Key::Z | Key::Y))
        }
        Event::Ime(_) | Event::PointerButton { .. } => true,
        _ => false,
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
    if range.is_empty() {
        CCursorRange::one(primary)
    } else {
        CCursorRange { primary, ..range }
    }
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

    /// What to paste for `pasted` at the caret: its Markdown, if it was
    /// copied here and formatting makes sense there.
    fn markdown_to_paste(&mut self, ctx: &egui::Context, pasted: &str) -> Option<String> {
        let markdown = self.own_markdown(pasted)?;
        let select = self.selected_bytes(ctx);
        let text = Arc::clone(&self.tab().doc.text);
        let analysis = self.tab_mut().doc.formatted_analysis();
        if analysis.in_code_block(select.start) {
            return None;
        }
        // Inside formatted text, what is pasted takes the formatting there.
        let inside = analysis
            .spans()
            .iter()
            .any(|span| span.content.start < select.start && select.end < span.content.end);
        if inside {
            return None;
        }
        // A line that would not show as what was copied: plain.
        if !pasted.contains('\n') {
            let whole = format!("{}{markdown}{}", &text[..select.start], &text[select.end..]);
            let new = crate::live_format::analyze(&whole);
            let end = select.start + markdown.len();
            let shown = new.copied(&whole, &(select.start..end)).plain;
            let kept = new.copied(&whole, &(0..select.start)).plain
                == analysis.copied(&text, &(0..select.start)).plain;
            if shown != pasted || !kept {
                return None;
            }
        }
        Some(markdown)
    }

    /// Before the editor reads this frame's input: do the edits that touch
    /// hidden marks here, and take their events away.
    pub(crate) fn hidden_mark_keys(&mut self, ui: &egui::Ui) {
        let ctx = ui.ctx().clone();
        // Keys that had to wait for the frame before.
        let waiting = std::mem::take(&mut self.waiting_keys);
        if !waiting.is_empty() {
            ui.input_mut(|input| drop(input.events.splice(0..0, waiting)));
        }
        let mut events = ui.input(|input| input.events.clone());
        let mut stopped = None;
        let mut handled = vec![false; events.len()];
        let mut done_any = false;
        for index in 0..events.len() {
            if matches!(events[index], Event::Copy | Event::Cut) {
                let select = self.selected_bytes(&ctx);
                if !select.is_empty() {
                    self.copy_clean(&ctx, &select);
                    if matches!(events[index], Event::Copy) {
                        handled[index] = true;
                        done_any = true;
                        continue;
                    }
                    // Copied: what is left of a cut is a deletion.
                    events[index] = Event::Key {
                        key: Key::Delete,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    };
                    let event = events[index].clone();
                    ui.input_mut(|input| input.events[index] = event);
                }
            }
            if let Event::Paste(pasted) = &events[index]
                && let Some(markdown) = self.markdown_to_paste(&ctx, pasted)
            {
                let event = Event::Paste(markdown);
                ui.input_mut(|input| input.events[index] = event.clone());
                events[index] = event;
            }
            let event = &events[index];
            let Some(action) = action_of(event) else {
                if moves_caret(event) {
                    stopped = Some(index);
                    break;
                }
                continue;
            };
            let chars = self.editor_selection(&ctx);
            if (matches!(event, Event::Cut) && chars.is_empty()) || self.in_shown_block(&chars) {
                stopped = Some(index);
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
                stopped = Some(index);
                break;
            };
            self.apply_outcome(&ctx, outcome);
            self.editor_ops.scroll_to_caret = true;
            handled[index] = true;
            done_any = true;
        }
        // What comes after the editor's own doing is looked at next frame.
        if let Some(stopped) = stopped
            && events[stopped + 1..]
                .iter()
                .any(|event| action_of(event).is_some() || moves_caret(event))
        {
            for (index, event) in events.iter().enumerate().skip(stopped + 1) {
                let waits = match event {
                    Event::Key { pressed, .. } => *pressed,
                    Event::Text(_) | Event::Paste(_) | Event::Cut | Event::Copy => true,
                    _ => false,
                };
                if waits {
                    self.waiting_keys.push(event.clone());
                    handled[index] = true;
                    done_any = true;
                }
            }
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
                let view = View::new(&text, analysis);
                // A mark between a sign and a letter is none for Markdown:
                // `(**word**)s` rather than `**(word)**s`.
                view.toggle(&select, kind)
                    .or_else(|| view.toggle(&without_signs(&text, &select), kind))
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
            let tail = &text[link.content.end..link.outer.end];
            let label = view.visible(link.content.clone());
            LinkDialog {
                tab,
                seq,
                range: link.outer.clone(),
                source: text[link.content.clone()].to_owned(),
                shown: label.clone(),
                label,
                rest: title_of(tail),
                target: link.target.to_string(),
                address: link.target.to_string(),
                existing: true,
                focus: true,
            }
        } else {
            let Some(range) = view.link_range(&select) else {
                self.notify(
                    ctx,
                    tr("Select text on one line, outside code, to link it."),
                );
                return;
            };
            let label = view.visible(range.clone());
            let trimmed = label.trim();
            let is_address = !trimmed.contains(char::is_whitespace)
                && (trimmed.contains("://") || trimmed.starts_with("www."));
            LinkDialog {
                tab,
                seq,
                source: text[range.clone()].to_owned(),
                shown: label.clone(),
                range,
                address: if is_address {
                    trimmed.to_owned()
                } else {
                    String::new()
                },
                label,
                rest: String::new(),
                target: String::new(),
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
        let sections = crate::links::sections(&self.tab().doc.text);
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
                ui.label(tr("Text:"));
                let label = egui::TextEdit::singleline(&mut dialog.label)
                    .id(egui::Id::new("link_label_input"))
                    .desired_width(f32::INFINITY);
                enter |= ui.add(label).lost_focus();
                ui.label(tr("Address:"));
                let address = egui::TextEdit::singleline(&mut dialog.address)
                    .id(egui::Id::new(ADDRESS_ID))
                    .hint_text("https://…")
                    .desired_width(f32::INFINITY);
                let address = ui.add(address);
                if std::mem::take(&mut dialog.focus) {
                    address.request_focus();
                }
                enter |= address.lost_focus();
                if !sections.is_empty() {
                    ui.label(tr("Or a section of this document:"));
                    let chosen = sections
                        .iter()
                        .find(|(_, name, _)| dialog.address.strip_prefix('#') == Some(name))
                        .map_or_else(|| tr("Choose…"), |(title, _, _)| title.as_str());
                    egui::ComboBox::from_id_salt("link_section")
                        .width(ui.available_width())
                        .selected_text(chosen)
                        .show_ui(ui, |ui| {
                            for (title, name, _) in &sections {
                                if ui.selectable_label(false, title).clicked() {
                                    dialog.address = format!("#{name}");
                                    if dialog.label.trim().is_empty() {
                                        dialog.label.clone_from(title);
                                    }
                                }
                            }
                        });
                }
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
            self.focus_editor = true;
            let same_label = dialog.label == dialog.shown && !dialog.source.is_empty();
            if dialog.existing && same_label && dialog.address == dialog.target {
                return;
            }
            let text = Arc::clone(&self.tab().doc.text);
            let shown = if dialog.label.trim().is_empty() {
                dialog.address.trim()
            } else {
                dialog.label.as_str()
            };
            let outcome = {
                let analysis = self.tab_mut().doc.formatted_analysis();
                let view = View::new(&text, analysis);
                // With its formatting, where Markdown allows it.
                let full = view.link(&dialog.range, &dialog.source, &dialog.address, &dialog.rest);
                if same_label && view.link_is_clean(&dialog.range, shown, &full) {
                    full
                } else {
                    let label = escape_label(shown);
                    view.link(&dialog.range, &label, &dialog.address, &dialog.rest)
                }
            };
            self.apply_outcome(ctx, outcome);
        } else if answer == Some(cancel) {
            self.focus_editor = true;
        } else if answer == Some(1) {
            let label = dialog.source.clone();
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
