//! `|` is the caret, `«…»` a selection.

use super::*;

/// A text and its selection, from the notation above.
fn parse(marked: &str) -> (String, Range<usize>) {
    let mut text = String::new();
    let (mut start, mut end) = (0, 0);
    for c in marked.chars() {
        match c {
            '|' => (start, end) = (text.len(), text.len()),
            '«' => start = text.len(),
            '»' => end = text.len(),
            c => text.push(c),
        }
    }
    (text, start..end)
}

fn show(text: &str, select: &Range<usize>) -> String {
    let mut out = text.to_owned();
    if select.is_empty() {
        out.insert(select.start, '|');
    } else {
        out.insert(select.end, '»');
        out.insert(select.start, '«');
    }
    out
}

/// One editor: the text, its caret, and what the app keeps with them.
struct Editor {
    text: String,
    select: Range<usize>,
    pending: Pending,
    resume: Option<Resume>,
}

impl Editor {
    fn new(marked: &str) -> Self {
        let (text, select) = parse(marked);
        Self {
            text,
            select,
            pending: Pending::default(),
            resume: None,
        }
    }

    fn act(&mut self, action: Action<'_>) -> &mut Self {
        let analysis = analyze(&self.text);
        let view = View::new(&self.text, &analysis);
        let done = view.edit(
            &self.select,
            action,
            "\n",
            &self.pending,
            self.resume.as_ref(),
        );
        let done = done.unwrap_or_else(|| view.plain_edit(&self.select, action, "\n"));
        self.pending = done.pending;
        self.resume = done.resume;
        self.text = done.text;
        self.select = done.select;
        self
    }

    fn typed(&mut self, text: &str) -> &mut Self {
        for c in text.chars() {
            if c == '\n' {
                self.act(Action::Enter);
            } else {
                self.act(Action::Insert(&c.to_string()));
            }
        }
        self
    }

    fn back(&mut self, times: usize) -> &mut Self {
        for _ in 0..times {
            self.act(Action::Backspace(false));
        }
        self
    }

    fn format(&mut self, kind: SpanKind) -> &mut Self {
        if self.select.is_empty() {
            self.pending.toggle(self.select.start, kind);
            return self;
        }
        let analysis = analyze(&self.text);
        let done = View::new(&self.text, &analysis).toggle(&self.select, kind);
        assert!(done.is_some(), "{}", self.shown());
        if let Some(done) = done {
            self.text = done.text;
            self.select = done.select;
        }
        self
    }

    fn step(&mut self, forward: bool) -> &mut Self {
        let analysis = analyze(&self.text);
        let view = View::new(&self.text, &analysis);
        let from = self.select.start;
        let (to, how) = if forward {
            (view.step_over(from), Move::StepForward)
        } else {
            (view.step_back(from), Move::StepBack)
        };
        let to = view.moved(from, to, how);
        self.select = to..to;
        self.resume = None;
        self
    }

    fn shown(&self) -> String {
        show(&self.text, &self.select)
    }

    fn essence(&self) -> String {
        essence_of(&self.text)
    }
}

fn del(editor: &mut Editor) -> &mut Editor {
    editor.act(Action::Delete(false))
}

fn bold(editor: &mut Editor) -> &mut Editor {
    editor.format(SpanKind::Strong)
}

fn check(start: &str, act: impl FnOnce(&mut Editor) -> &mut Editor, wanted: &str) {
    let mut editor = Editor::new(start);
    act(&mut editor);
    assert_eq!(editor.shown(), wanted, "from {start:?}");
}

#[test]
fn typing_at_the_end_of_bold_stays_bold() {
    check("**bol|**", |e| e.typed("d"), "**bold|**");
    check("a **bol|** c", |e| e.typed("d"), "a **bold|** c");
    // A space would end it for Markdown; it stands outside until the next
    // letter takes it in.
    check("**one|**", |e| e.typed(" "), "**one** |");
    check("**one|**", |e| e.typed(" two"), "**one two|**");
    check("***one|***", |e| e.typed("  two x"), "***one  two x|***");
    check("~~one|~~ z", |e| e.typed(" two"), "~~one two|~~ z");
}

#[test]
fn formatting_switched_on_at_the_caret_applies_to_what_is_typed() {
    let strong = SpanKind::Strong;
    check(
        "a |",
        |e| e.format(strong).typed("one two"),
        "a **one two|**",
    );
    check("|", |e| e.format(strong).typed("x"), "**x|**");
    check("- |", |e| e.format(strong).typed("x y"), "- **x y|**");
    // And off again.
    check(
        "**one|**",
        |e| e.format(strong).typed(" two").typed("!"),
        "**one** two!|",
    );
    check(
        "**one two|**",
        |e| e.back(1).format(strong).typed("x"),
        "**one tw**x|",
    );
    check("**on|e**", |e| e.format(strong).typed("x"), "**on**x|**e**");
    check(
        "a |",
        |e| e.format(strong).format(SpanKind::Emphasis).typed("b c"),
        "a ***b c|***",
    );
    check("a |", |e| e.format(SpanKind::Code).typed("b c"), "a `b c|`");
    check(
        "a |",
        |e| e.format(strong).format(strong).typed("b"),
        "a b|",
    );
}

#[test]
fn backspace_never_breaks_a_mark() {
    check("**bold|**", |e| e.back(1), "**bol|**");
    check("a **b|** c", |e| e.back(1), "a | c");
    check("**one tw|**", |e| e.back(2), "**one** |");
    check("**one tw|**", |e| e.back(2).typed("x"), "**one x|**");
    check("**one tw|**", |e| e.back(3), "**one|**");
    check("**a**b|", |e| e.back(1), "**a|**");
    check("**a**b|", |e| e.back(2), "|");
    check("[site](http://x.y)|", |e| e.back(1), "[sit|](http://x.y)");
    check("[s](http://x.y)|", |e| e.back(1), "|");
    check(r"a \*|", |e| e.back(1), "a |");
}

#[test]
fn backspace_at_the_start_turns_a_line_into_plain_text() {
    check("## |Title", |e| e.back(1), "|Title");
    check("- |item", |e| e.back(1), "|item");
    check("- [ ] |item", |e| e.back(1), "|item");
    check("> |said", |e| e.back(1), "|said");
    check("# |**T** x", |e| e.back(1), "|**T** x");
    check("one\n**|two**", |e| e.back(1), "one|**two**");
    check("one\n\n---\n|two", |e| e.back(1), "one\n\n|two");
    check("one\n\n---|\ntwo", |e| e.back(1), "one\n|\ntwo");
    check("```\n|let x\n```\nz", |e| e.back(1), "|let x\nz");
    check("```\nlet x\n```\n|z", |e| e.back(1), "```\nlet x|\n```\nz");
}

#[test]
fn delete_joins_lines_without_their_marks() {
    check("one|\n## two", del, "one|two");
    check("one|\n- **two**", del, "one|**two**");
    check("a|**bold**", del, "a|**old**");
    check("a|**b** c", del, "a| c");
    check("**bold|**\nnext", del, "**bold|**next");
}

#[test]
fn deleting_a_selection_keeps_what_is_left_formatted() {
    check("a **bo«ld** c»d", del, "a **bo|**d");
    check("a **«bo»ld** c", del, "a |**ld** c");
    check("a **«bold»** c", del, "a | c");
    check("a **«one »two** c", del, "a |**two** c");
    check("a **«one» two** c", del, "a | **two** c");
    check("x «a **bold** b» y", del, "x | y");
    check("# «Title\n»text", del, "|text");
    check("text\n«text\n»## Title", del, "text\n## |Title");
    check("# Ti«tle\n## Oth»er", del, "# Ti|er");
    check("a«b\n```\nco»de\n```\nz", del, "a|de\nz");
}

#[test]
fn typing_over_bold_is_bold() {
    check("a **«bold»** c", |e| e.typed("new"), "a **new|** c");
    check("a **bo«ld»** c", |e| e.typed("x y"), "a **box y|** c");
    check("«plain»", |e| e.typed("x"), "x|");
}

#[test]
fn enter_closes_formatting_on_its_line() {
    check("**bold|**", |e| e.typed("\nx"), "**bold**\nx|");
    check("- **bold|**", |e| e.typed("\nx"), "- **bold**\n- x|");
    check("**one |two**", |e| e.typed("\n"), "**one** \n**|two**");
    check("## |Title", |e| e.typed("\n"), "\n## |Title");
    check("## Title|", |e| e.typed("\nx"), "## Title\nx|");
    check("- a\n- |", |e| e.typed("\n"), "- a\n|");
    check("a\n\n---|", |e| e.typed("x"), "a\n\n---\nx|");
    check("```\na\n```|", |e| e.typed("x"), "```\na\n```\nx|");
}

#[test]
fn arrows_step_over_marks_as_if_they_were_not_there() {
    let text = "|a **bold** [l](http://x) b\n## T\n- [ ] x";
    let visible = "a bold l b\nT\nx";
    let mut editor = Editor::new(text);
    let mut stops = vec![editor.select.start];
    loop {
        let from = editor.select.start;
        editor.step(true);
        if editor.select.start == from {
            break;
        }
        stops.push(editor.select.start);
    }
    assert_eq!(stops.len(), visible.chars().count() + 1, "{stops:?}");
    for stop in stops.iter().rev() {
        assert_eq!(editor.select.start, *stop, "going back");
        editor.step(false);
    }
}

#[test]
fn code_fences_are_jumped_over() {
    check(
        "a\n```\n|b\n```\nc",
        |e| e.step(false),
        "a|\n```\nb\n```\nc",
    );
    check("a|\n```\nb\n```\nc", |e| e.step(true), "a\n```\n|b\n```\nc");
    check("a\n```\nb|\n```\nc", |e| e.step(true), "a\n```\nb\n```\n|c");
}

#[test]
fn formatting_a_selection_ignores_the_marks_in_it() {
    check("a «one» b", bold, "a **«one»** b");
    check("a **«one»** b", bold, "a «one» b");
    check("a «**one**» b", bold, "a «one» b");
    check("**one «two» three**", bold, "**one** «two» **three**");
    check("**one «two»**", bold, "**one** «two»");
    check("**one** «two»", bold, "**one** **«two»**");
    check("«**one** two»", bold, "**«one two»**");
    check("«a\n- b»", bold, "**«a**\n- **b»**");
    check("«# T»", bold, "# **«T»**");
    check("«one »b", bold, "**«one»** b");
    check("*i «j* k»", bold, "***i «j* k»**");
}

#[test]
fn links_are_written_safely() {
    let text = "see here now";
    let analysis = analyze(text);
    let view = View::new(text, &analysis);
    for (label, address) in [
        ("here", "https://a.b/c"),
        ("a [b] c", "https://a.b/x(y)"),
        ("here", "C:\\My files\\a b.md"),
    ] {
        let done = view.link(&(4..8), &escape_label(label), address, "");
        let wanted: String = format!("see {label} now").split_whitespace().collect();
        assert_eq!(essence_of(&done.text), wanted, "{}", done.text);
        let analysis = analyze(&done.text);
        assert_eq!(analysis.spans().len(), 1);
    }
}

#[test]
fn numbered_lists_keep_what_is_on_the_line() {
    for (from, to) in [
        ("1. [lien](http://a.b)|", "1. [lien](http://a.b)\n2. |"),
        ("1. **gras|**", "1. **gras**\n2. |"),
        ("1. un **gr|as** mot", "1. un **gr**\n2. **|as** mot"),
        ("1. `code`|", "1. `code`\n2. |"),
        ("> 1. **gras|**", "> 1. **gras**\n> 2. |"),
        ("1. [ ] fait|", "1. [ ] fait\n2. [ ] |"),
        ("1. a\n2. [ ] |", "1. a\n|"),
    ] {
        check(from, |e| e.act(Action::Enter), to);
    }
    check("1. [ ] |a", |e| e.back(1), "1. |a");
    check("1. [ ] **|a**", |e| e.back(1), "1. **|a**");
}

#[test]
fn spaces_after_a_line_mark_are_text() {
    check("- «mot» suite", |e| e.typed("x"), "- x| suite");
    check("# «Mon» titre", |e| e.typed("x"), "# x| titre");
    check("- a| suite", |e| e.back(1).typed("x"), "- x| suite");
}

#[test]
fn lines_under_the_text_stay_what_they_are() {
    check("a\n|\n---\nb", |e| e.back(1), "a|\n\n---\nb");
    check("a|\n\n---\nb", del, "a|\n\n---\nb");
    check("a\n\n|\n---\nb", |e| e.typed("x"), "a\n\nx|\n\n---\nb");
    check("Titre|\n---\nx", |e| e.typed("\n"), "Titre\n---\n|\nx");
    check("**a|**\n===\nx", |e| e.typed("\ny"), "**a**\n===\ny|\nx");
    check("T|\n===\nx", |e| e.back(1), "|\nx");
    check("T|\n===", |e| e.back(1), "|");
    check("- a|\n  - b", del, "- a|b");
}

#[test]
fn lines_pasted_into_formatted_text_do_not_break_it() {
    check(
        "**gr|as** x",
        |e| e.act(Action::Insert("a\n\nb")),
        "**gr**a\n\nb|**as** x",
    );
    check("`co|de`", |e| e.typed("`"), "``co`|de``");
}

#[test]
fn links_take_in_whole_formatted_words() {
    for (from, to) in [
        (
            "un «deux **trois» quatre** x",
            Some("deux **trois quatre**"),
        ),
        ("b «**c**»", Some("**c**")),
        ("«un `a*b`» x", Some("un `a*b`")),
        ("**a «b» c**", Some("b")),
        ("un «![im](a.png) x»", Some("![im](a.png) x")),
        ("- «un\n- deux»", None),
        ("```\n«code»\n```", None),
    ] {
        let (text, select) = parse(from);
        let analysis = analyze(&text);
        let range = View::new(&text, &analysis).link_range(&select);
        assert_eq!(range.map(|range| &text[range]), to, "{from}");
    }
}

#[test]
fn crlf_line_breaks_stay_whole() {
    let text = "**a**\r\n## b\r\n";
    let analysis = analyze(text);
    let view = View::new(text, &analysis);
    let run = |at: usize, action| {
        view.edit(&(at..at), action, "\r\n", &Pending::default(), None)
            .map(|done| show(&done.text, &done.select))
    };
    assert_eq!(
        run(3, Action::Enter).as_deref(),
        Some("**a**\r\n|\r\n## b\r\n")
    );
    assert_eq!(
        run(3, Action::Delete(false)).as_deref(),
        Some("**a|**b\r\n")
    );
}

/// Random edits with letters, spaces, Enter, Backspace, Delete and bold:
/// the visible text must change exactly as in a plain editor.
#[test]
fn random_editing_never_shows_or_loses_anything() {
    const ROUNDS: usize = 2000;
    const START: &str = "# Titre **gras** ici\n\nUn *mot* et **deux mots ~~barres~~ la** fin.\n\
        - un **point**\n- [x] fait [lien](https://a.b) z\n> cite **ceci**\n\n\
        ```\nlet a = b;\n```\n\napres `code` et ***tout***\n\n---\n\nbout\n";
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    let mut random = move |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % below.max(1) as u64) as usize
    };
    let mut failures = Vec::new();
    for round in 0..ROUNDS {
        let mut editor = Editor::new(START);
        let analysis = analyze(&editor.text);
        let view = View::new(START, &analysis);
        let at = view.snap(random(START.len() + 1), Move::Jump);
        editor.select = at..at;
        let mut log = vec![editor.shown()];
        for _ in 0..8 {
            let before = editor.essence();
            let caret_before = {
                let analysis = analyze(&editor.text);
                let view = View::new(&editor.text, &analysis);
                let visible = view.visible(0..editor.select.start);
                visible.chars().filter(|c| !c.is_whitespace()).count()
            };
            let choice = random(8);
            let mut wanted: Option<String> = None;
            let insert = |c: &str| {
                let mut chars: Vec<char> = before.chars().collect();
                chars.splice(caret_before..caret_before, c.chars());
                chars.into_iter().collect::<String>()
            };
            match choice {
                0 | 1 => {
                    wanted = Some(insert("q"));
                    editor.typed("q");
                }
                2 => {
                    wanted = Some(before.clone());
                    editor.typed(" ");
                }
                3 => {
                    wanted = Some(before.clone());
                    editor.typed("\n");
                }
                4 | 5 => {
                    editor.act(if choice == 4 {
                        Action::Backspace(false)
                    } else {
                        Action::Delete(false)
                    });
                    // At most one visible character less.
                    let (old, new) = (before.chars().count(), editor.essence().chars().count());
                    if new + 1 < old || new > old {
                        wanted = Some(format!("one char less than {before}"));
                    }
                }
                6 => {
                    editor.step(random(2) == 0);
                    wanted = Some(before.clone());
                }
                _ => {
                    wanted = Some(insert("w"));
                    editor.format(SpanKind::Strong).typed("w");
                }
            }
            log.push(format!("{choice}: {:?}", editor.shown()));
            if let Some(wanted) = wanted
                && wanted != editor.essence()
            {
                failures.push(format!(
                    "round {round}\n{}\nwanted {wanted}",
                    log.join("\n")
                ));
                break;
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} failures, the first:\n{}",
        failures.len(),
        failures
            .iter()
            .take(4)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n\n")
    );
}
