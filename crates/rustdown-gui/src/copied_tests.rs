use super::super::analyze;
use super::*;

/// Copy what is between `«` and `»`: (plain, Markdown).
fn copy(marked: &str) -> (String, String) {
    let start = marked.find('«').unwrap_or_default();
    let text = marked.replacen('«', "", 1);
    let end = text.find('»').unwrap_or(text.len());
    let text = text.replacen('»', "", 1);
    let copied = analyze(&text).copied(&text, &(start..end));
    let markdown = copied
        .markdown
        .unwrap_or_else(|| format!("={}", copied.plain));
    (copied.plain, markdown)
}

fn check(marked: &str, plain: &str, markdown: &str) {
    assert_eq!(copy(marked), (plain.into(), markdown.into()), "{marked:?}");
}

#[test]
fn formatted_text_is_copied_clean_wherever_the_selection_starts() {
    for (open, shown, close) in [
        ("**", "texte en gras", "**"),
        ("__", "texte en gras", "__"),
        ("*", "texte italique", "*"),
        ("_", "texte italique", "_"),
        ("~~", "texte barré", "~~"),
        ("`", "du code", "`"),
        ("[", "texte hyperlink", "](claude.ai)"),
        ("[", "lien", "](<a b> \"titre\")"),
        ("***", "gras et italique", "***"),
        ("*~~", "italique et barré", "~~*"),
        ("**~~", "gras et barré", "~~**"),
        ("***~~", "les trois", "~~***"),
        ("[***~~", "tout", "~~***](claude.ai)"),
        ("**[", "lien gras", "](claude.ai)**"),
        ("**`", "code gras", "`**"),
        ("<b>", "html", "</b>"),
        ("<i>**", "html et gras", "**</i>"),
    ] {
        let whole = format!("{open}{shown}{close}");
        // Every way to hold the marks, or some of them.
        for from in 0..=open.len() {
            for to in 0..=close.len() {
                let (left, held) = open.split_at(from);
                let (kept, right) = close.split_at(to);
                let (plain, markdown) =
                    copy(&format!("avant {left}«{held}{shown}{kept}»{right} après"));
                assert_eq!(plain, shown, "{whole} {from} {to}");
                assert_eq!(markdown, whole, "{whole} {from} {to}");
            }
        }
    }
}

#[test]
fn parts_of_formatted_text_keep_their_formatting() {
    check("a **gr«as»** b", "as", "**as**");
    check("a **gr«as** b»", "as b", "**as** b");
    check("«a **gr»as** b", "a gr", "a **gr**");
    check("**un« deux »trois**", " deux ", " **deux** ");
    check("**un *d«eux* tr»ois**", "eux tr", "***eux* tr**");
    check("a «b **»c**", "b ", "=b ");
    check("**c«** d»", " d", "= d");
    check("[un «lien»](x.fr)", "lien", "[lien](x.fr)");
    check("«![chat](c.png)» x", "chat", "![chat](c.png)");
    check("«5 \\* 3»", "5 * 3", "5 \\* 3");
    check("5 \\«* 3»", "* 3", "\\* 3");
    check("«db_bias * 2»", "db_bias * 2", "=db_bias * 2");
}

#[test]
fn blocks_are_copied_as_one_sees_them() {
    check("# «Titre»\n", "Titre", "=Titre");
    check("«# Titre\n\ntexte»", "Titre\n\ntexte", "# Titre\n\ntexte");
    check("# «Titre\n\ntexte»", "Titre\n\ntexte", "# Titre\n\ntexte");
    check("«Titre\n===\ntexte»", "Titre\ntexte", "Titre\n===\ntexte");
    check(
        "* «un\n* **deux**\n  + trois»",
        "- un\n- deux\n  - trois",
        "* un\n* **deux**\n  + trois",
    );
    check("- «un»\n- deux", "un", "=un");
    check("«1. un\n2. deux»", "1. un\n2. deux", "=1. un\n2. deux");
    check(
        "- [ ] «un\n- [x] deux\n1. [x] trois»",
        "\u{2610} un\n\u{2611} deux\n1. \u{2611} trois",
        "- [ ] un\n- [x] deux\n1. [x] trois",
    );
    check("> «a\n>\n> b»", "a\n\nb", "> a\n>\n> b");
    check("«a\n\n***\n\nb»", "a\n\n---\n\nb", "a\n\n***\n\nb");
    check("«a  \nb\\\nc»", "a\nb\nc", "a  \nb\\\nc");
    check(
        "«**a**\r\n\r\n**b**»\r\n",
        "a\r\n\r\nb",
        "**a**\r\n\r\n**b**",
    );
    check("«a\n\n\n\nb»", "a\n\n\n\nb", "=a\n\n\n\nb");
}

#[test]
fn code_keeps_its_signs_and_loses_its_fences() {
    check(
        "```rust\n«a **b**\n  c»\n```\n",
        "a **b**\n  c",
        "=a **b**\n  c",
    );
    check(
        "«x\n```rust\na *b*\n```\ny»",
        "x\na *b*\ny",
        "x\n```rust\na *b*\n```\ny",
    );
    check("«```\na\n```»\n", "a", "```\na\n```");
    check("```\na\n«b\n```\ny»", "b\ny", "```\nb\n```\ny");
    check("«x\n```\na»\nb\n```\n", "x\na", "x\n```\na\n```");
}

#[test]
fn tables_are_copied_as_cells() {
    let table = "| A | **B** |\n|---|---|\n| 1 | `2` |\n| 3 | 4 |";
    check(&format!("«{table}»\n"), "A\tB\n1\t2\n3\t4", table);
    check(
        "| A | B |\n|---|---|\n«| 1 | 2 |\n| 3 | 4 |»\n",
        "1\t2\n3\t4",
        "=1\t2\n3\t4",
    );
    check("| A | B |\n|---|---|\n| «**1**» | 2 |\n", "1", "**1**");
    check(
        "«x\n\n| A | B |\n|---|---|\n| 1 |» 2 |\n",
        "x\n\nA\tB\n1",
        "x\n\n| A | B |\n|---|---|\n| 1 | 2 |",
    );
}

/// Any selection of a document with everything in it.
#[test]
fn no_selection_lets_a_mark_through() {
    let text = "# Un **titre**\r\n\r\nDu *texte ~~barré~~* et [un **lien**](claude.ai).\r\n\
                \r\n- un ***point***\r\n  - [x] ~~fait~~\r\n\r\n> **cité**\r\n\r\n\
                | A | *B* |\r\n|---|---|\r\n| **1** | 2 |\r\n\r\n```\r\ncode\r\n```\r\n";
    let analysis = analyze(text);
    let stops: Vec<usize> = (0..=text.len())
        .filter(|&at| text.is_char_boundary(at))
        .collect();
    for (index, &from) in stops.iter().enumerate() {
        for &to in &stops[index + 1..] {
            let copied = analysis.copied(text, &(from..to));
            let plain = copied.plain.replace("---", "");
            assert!(
                !plain.contains(['*', '~', '#', '[', ']', '|', '>', '`']),
                "{:?} gives {plain:?}",
                &text[from..to]
            );
            // And what we paste back shows the same.
            // (a table: with its whole rows).
            if let Some(markdown) = copied.markdown.filter(|text| !text.contains("|---")) {
                let markdown = &markdown;
                let again = analyze(markdown).copied(markdown, &(0..markdown.len()));
                let words = |text: &str| -> String {
                    text.chars().filter(|c| c.is_alphanumeric()).collect()
                };
                let (shown, back) = (words(&copied.plain), words(&again.plain));
                assert!(
                    back.starts_with(&shown),
                    "{:?}: {shown:?}, back {back:?} from {markdown:?}",
                    &text[from..to]
                );
            }
        }
    }
}
