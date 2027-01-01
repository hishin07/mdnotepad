//! The interface in French.  Texts are written in English in the code and
//! looked up here when they are shown, so the code stays close to
//! upstream; tests see them in English.
//!
//! [`tr`] is for texts as they are, [`trf`] for ones with values in them
//! (`{}`, in order).  A text missing from the table shows in English, and
//! fails the test at the end of this file.

use std::fmt::Display;

use eframe::egui;

/// `text` in the interface's language.
pub(crate) fn tr(text: &str) -> &str {
    if cfg!(test) {
        text
    } else {
        french(text).unwrap_or(text)
    }
}

/// [`tr`] of `text` with each `{}` replaced by the next of `values`.
pub(crate) fn trf(text: &str, values: &[&dyn Display]) -> String {
    fill(tr(text), values)
}

fn fill(text: &str, values: &[&dyn Display]) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    let mut values = values.iter();
    for (index, part) in text.split("{}").enumerate() {
        if index > 0
            && let Some(value) = values.next()
        {
            out.push_str(&value.to_string());
        }
        out.push_str(part);
    }
    out
}

/// A shortcut as the keys are labelled (`Ctrl+Maj+P`).
pub(crate) fn keys(ctx: &egui::Context, shortcut: egui::KeyboardShortcut) -> String {
    let keys = ctx.format_shortcut(&shortcut);
    if cfg!(test) { keys } else { french_keys(&keys) }
}

fn french_keys(keys: &str) -> String {
    keys.split('+')
        .map(|key| match key {
            "Shift" => "Maj",
            "Delete" => "Suppr",
            "Enter" => "Entrée",
            key => key,
        })
        .collect::<Vec<_>>()
        .join("+")
}

fn french(text: &str) -> Option<&'static str> {
    FRENCH
        .iter()
        .find(|(english, _)| *english == text)
        .map(|(_, french)| *french)
}

const FRENCH: &[(&str, &str)] = &[
    // Menus
    ("File", "Fichier"),
    ("Edit", "Modifier"),
    ("View", "Affichage"),
    ("New tab", "Nouvel onglet"),
    ("Open…", "Ouvrir…"),
    ("Quick open…", "Ouverture rapide…"),
    ("Recent files", "Fichiers récents"),
    ("No recent files", "Aucun fichier récent"),
    ("Clear recent files", "Effacer la liste"),
    ("Save", "Enregistrer"),
    ("Save as…", "Enregistrer sous…"),
    ("Save all", "Tout enregistrer"),
    ("Print…", "Imprimer…"),
    ("Save as PDF…", "Enregistrer en PDF…"),
    ("Close tab", "Fermer l'onglet"),
    ("Exit", "Quitter"),
    ("Undo", "Annuler"),
    ("Redo", "Rétablir"),
    ("Cut", "Couper"),
    ("Copy", "Copier"),
    ("Copy as formatted text", "Copier avec la mise en forme"),
    ("Paste", "Coller"),
    ("Paste image", "Coller une image"),
    ("Delete", "Supprimer"),
    ("Find…", "Rechercher…"),
    ("Find next", "Rechercher le suivant"),
    ("Find previous", "Rechercher le précédent"),
    ("Replace…", "Remplacer…"),
    ("Go to…", "Atteindre…"),
    ("Select all", "Sélectionner tout"),
    ("Insert time/date", "Insérer l'heure et la date"),
    ("Add 30 lines", "Ajouter 30 lignes"),
    (
        "Remove extra empty lines",
        "Retirer les lignes vides en trop",
    ),
    ("Formatted", "Mis en forme"),
    ("Raw", "Texte brut"),
    ("Zoom", "Zoom"),
    ("Zoom in", "Zoom avant"),
    ("Zoom out", "Zoom arrière"),
    ("Restore default zoom", "Zoom par défaut"),
    ("Font", "Police"),
    ("Status bar", "Barre d'état"),
    ("Word wrap", "Retour à la ligne automatique"),
    ("Markdown marks", "Symboles Markdown"),
    ("Spell check", "Vérification de l'orthographe"),
    ("Formatting toolbar", "Barre de mise en forme"),
    ("Outline", "Sections"),
    ("Outline on the left", "Sections à gauche"),
    ("Focus mode", "Mode concentration"),
    ("Heading colours", "Titres en couleur"),
    // Settings
    ("Settings", "Paramètres"),
    ("Theme", "Thème"),
    ("Light", "Clair"),
    ("Dark", "Sombre"),
    ("Paper", "Papier"),
    ("Neon", "Néon"),
    ("Use system setting", "Comme Windows"),
    ("Open files in", "Ouvrir les fichiers dans"),
    ("New window", "Une nouvelle fenêtre"),
    ("A new tab", "Un nouvel onglet"),
    ("When MdNotePad starts", "Au démarrage de MdNotePad"),
    ("Start a new session", "Démarrer une nouvelle session"),
    (
        "Continue the previous session",
        "Continuer la session précédente",
    ),
    ("Scroll speed (lines)", "Vitesse de défilement (lignes)"),
    ("Auto", "Auto"),
    (
        "Lines per mouse wheel notch (Auto: as set in Windows)",
        "Lignes par cran de molette (Auto : comme dans Windows)",
    ),
    (
        "Zoom the whole window (Ctrl+Plus, Ctrl+Minus, Ctrl+0)",
        "Zoom de toute la fenêtre (Ctrl+Plus, Ctrl+Moins, Ctrl+0)",
    ),
    (
        "Close window with last tab",
        "Fermer la fenêtre avec le dernier onglet",
    ),
    (
        "Make MdNotePad the default for .md and .txt files…",
        "Ouvrir les .md et .txt avec MdNotePad…",
    ),
    (
        "Remove .md and .txt file associations",
        "Retirer l'association des .md et .txt",
    ),
    ("About MdNotePad", "À propos de MdNotePad"),
    // Toolbar
    ("Style", "Style"),
    ("Lists", "Listes"),
    ("Insert", "Insérer"),
    ("Bold", "Gras"),
    ("Italic", "Italique"),
    ("Strikethrough", "Barré"),
    ("Inline code", "Code dans le texte"),
    ("Link", "Lien"),
    ("Bulleted list", "Liste à puces"),
    ("Numbered list", "Liste numérotée"),
    ("Task list", "Liste de tâches"),
    ("Quote", "Citation"),
    ("Code block", "Bloc de code"),
    ("Horizontal rule below", "Ligne horizontale en dessous"),
    ("Horizontal rule above", "Ligne horizontale au-dessus"),
    ("Table", "Tableau"),
    ("Column 1", "Colonne 1"),
    ("| Column 1 | Column 2 |", "| Colonne 1 | Colonne 2 |"),
    ("| -------- | -------- |", "| --------- | --------- |"),
    ("| Text     | Text     |", "| Texte     | Texte     |"),
    (
        "Switch to Edit or Raw to format text",
        "Passe en mode mis en forme ou texte brut pour modifier le texte",
    ),
    // Outline
    ("Hide the outline", "Masquer les sections"),
    ("Collapse all", "Tout replier"),
    ("Expand all", "Tout déplier"),
    ("Back to the top", "Retour en haut"),
    ("No headings found.", "Aucun titre dans ce document."),
    ("Show fewer heading levels", "Afficher moins de niveaux"),
    ("Show more heading levels", "Afficher plus de niveaux"),
    // Status bar
    ("Edit: formatted text", "Texte mis en forme"),
    (
        "Raw: the Markdown as plain text",
        "Le fichier tel quel, avec ses symboles",
    ),
    ("Ln {}, Col {}", "Ligne {}, col. {}"),
    (
        "Ln {}, Col {}, {} selected",
        "Ligne {}, col. {}, {} sélectionnés",
    ),
    ("{} characters", "{} caractères"),
    ("{} words · {} lines", "{} mots · {} lignes"),
    (
        "Zoom (Ctrl+Plus / Ctrl+Minus, Ctrl+0 to reset)",
        "Zoom (Ctrl+Plus, Ctrl+Moins, Ctrl+0 pour revenir à 100 %)",
    ),
    ("Mixed", "Mixtes"),
    ("Raw (large file)", "Texte brut (gros fichier)"),
    (
        "Files over {} show as raw text in Edit: the formatted view would slow typing down",
        "Au-delà de {}, le fichier s'affiche en texte brut : la mise en forme ralentirait la frappe",
    ),
    ("Dismiss", "Masquer"),
    // Window
    ("New tab (Ctrl+T)", "Nouvel onglet (Ctrl+T)"),
    ("Minimize", "Réduire"),
    ("Restore down", "Restaurer"),
    ("Maximize", "Agrandir"),
    ("Close", "Fermer"),
    ("Close (Esc)", "Fermer (Échap)"),
    ("Untitled", "Sans titre"),
    ("Unsaved", "Non enregistré"),
    (
        "Focus mode: press F11 or Esc to leave",
        "Mode concentration : F11 ou Échap pour quitter",
    ),
    // Find
    ("Find:", "Rechercher :"),
    ("Search", "Texte à chercher"),
    ("Find previous (Shift+F3)", "Précédent (Maj+F3)"),
    ("Find next (F3)", "Suivant (F3)"),
    ("1 match", "1 résultat"),
    ("{} matches", "{} résultats"),
    ("replaced {}", "{} remplacement(s)"),
    ("Replace:", "Remplacer par :"),
    ("Replace with", "Nouveau texte"),
    ("Replace all", "Tout remplacer"),
    ("Go to line", "Atteindre une ligne"),
    ("Line number:", "Numéro de ligne :"),
    ("Go to", "Atteindre"),
    ("Type a line number.", "Tape un numéro de ligne."),
    (
        "The line number is beyond the total number of lines.",
        "Le document n'a pas autant de lignes.",
    ),
    ("Type part of a file name", "Une partie du nom du fichier"),
    ("Looking through the folder…", "Recherche dans le dossier…"),
    (
        "Open a folder to find its files here.",
        "Aucun autre fichier ouvert.",
    ),
    ("No matching files.", "Aucun fichier trouvé."),
    // Dialogs
    ("OK", "OK"),
    ("Cancel", "Annuler"),
    (
        "Do you want to save changes to {}?",
        "Enregistrer les modifications de {} ?",
    ),
    (
        "{} more unsaved after this one.",
        "Encore {} non enregistré(s) après celui-ci.",
    ),
    ("Don't save", "Ne pas enregistrer"),
    (
        "“{}” was changed by another program",
        "« {} » a été modifié par un autre programme",
    ),
    (
        "You have unsaved edits in this file.",
        "Tu as des modifications non enregistrées dans ce fichier.",
    ),
    (
        "Save as: save your text as a new file; this one stays as it is.\nIgnore: keep your text as it is; saving replaces the file.\nReload: open the file's new version; your edits are lost.",
        "Enregistrer sous : ton texte va dans un nouveau fichier, celui-ci ne change pas.\nIgnorer : tu gardes ton texte ; enregistrer remplacera le fichier.\nRecharger : tu ouvres la nouvelle version ; tes modifications sont perdues.",
    ),
    ("Ignore", "Ignorer"),
    ("Reload", "Recharger"),
    (
        "This file changed on disk since these unsaved edits were made. Check it before saving.",
        "Ce fichier a changé sur le disque depuis ces modifications non enregistrées. Vérifie-le avant d'enregistrer.",
    ),
    // Links
    ("Insert link", "Insérer un lien"),
    ("Edit link", "Modifier le lien"),
    ("Remove link", "Retirer le lien"),
    ("Text:", "Texte :"),
    ("Address:", "Adresse :"),
    (
        "Or a section of this document:",
        "Ou une section de ce document :",
    ),
    ("Choose…", "Choisir…"),
    (
        "Select text on one line, outside code, to link it.",
        "Sélectionne du texte sur une seule ligne, hors d'un bloc de code, pour en faire un lien.",
    ),
    ("Open link", "Ouvrir le lien"),
    ("Edit link…", "Modifier le lien…"),
    ("Copy address", "Copier l'adresse"),
    ("Ctrl+click to open", "Ctrl+clic pour ouvrir"),
    (
        "Not a text file that is there: {}",
        "Fichier texte introuvable : {}",
    ),
    (
        "This link cannot be opened: {}",
        "Ce lien ne peut pas être ouvert : {}",
    ),
    (
        "No section “{}” in this document.",
        "Pas de section « {} » dans ce document.",
    ),
    // Spelling, tables
    ("Delete repeated word", "Supprimer le mot répété"),
    ("No suggestions", "Aucune suggestion"),
    ("Looking for suggestions…", "Recherche de suggestions…"),
    ("Add to dictionary", "Ajouter au dictionnaire"),
    (
        "Spell check isn't available: Windows has no spell checker for your language.",
        "Vérification impossible : Windows n'a pas de correcteur pour ta langue.",
    ),
    ("Insert row above", "Insérer une ligne au-dessus"),
    ("Insert row below", "Insérer une ligne en dessous"),
    ("Insert column left", "Insérer une colonne à gauche"),
    ("Insert column right", "Insérer une colonne à droite"),
    ("Delete row", "Supprimer la ligne"),
    ("Delete column", "Supprimer la colonne"),
    // Notes and errors
    (
        "There are no extra empty lines.",
        "Il n'y a pas de ligne vide en trop.",
    ),
    (
        "This file has many empty lines. Edit > Remove extra empty lines tidies it.",
        "Ce fichier a beaucoup de lignes vides. Modifier > Retirer les lignes vides en trop",
    ),
    ("Copied as formatted text.", "Copié avec la mise en forme."),
    ("Couldn't copy: {}", "Copie impossible : {}"),
    (
        "There is no image on the clipboard.",
        "Il n'y a pas d'image dans le presse-papiers.",
    ),
    (
        "The image on the clipboard is in a format MdNotePad can't read.",
        "MdNotePad ne sait pas lire le format de l'image copiée.",
    ),
    ("Image pasted", "Image collée"),
    (
        "Save the image to insert a link to it in the document.",
        "Enregistre l'image pour l'insérer dans le document.",
    ),
    ("Save image…", "Enregistrer l'image…"),
    ("PNG image", "Image PNG"),
    (
        "Couldn't save the image: {}",
        "Impossible d'enregistrer l'image : {}",
    ),
    ("Image saved as {}.", "Image enregistrée : {}."),
    ("Open failed: {}", "Ouverture impossible : {}"),
    ("Save failed: {}", "Enregistrement impossible : {}"),
    (
        "Pre-save reload failed: {}",
        "Impossible de relire le fichier avant d'enregistrer : {}",
    ),
    ("Text", "Texte"),
    ("All files", "Tous les fichiers"),
    (
        "Opening the print dialog in your browser…",
        "L'impression s'ouvre dans ton navigateur…",
    ),
    ("Couldn't print: {}", "Impression impossible : {}"),
    (
        "A PDF is still being made.",
        "Un PDF est déjà en cours de création.",
    ),
    ("Making the PDF…", "Création du PDF…"),
    (
        "Couldn't make the PDF: {}",
        "Impossible de créer le PDF : {}",
    ),
    ("Saved {}.", "Enregistré : {}."),
    (
        "Save as PDF needs Microsoft Edge, which wasn't found. Use Print… and choose “Save as PDF” instead.",
        "Microsoft Edge est nécessaire et n'a pas été trouvé. Utilise Imprimer… puis « Enregistrer en PDF ».",
    ),
    (
        "Microsoft Edge didn't make the PDF (it said: {}).",
        "Microsoft Edge n'a pas créé le PDF (il dit : {}).",
    ),
    (
        "Couldn't save the PDF: {}",
        "Impossible d'enregistrer le PDF : {}",
    ),
    (
        "Save as PDF works on Windows only.",
        "Le PDF ne marche que sous Windows.",
    ),
    (
        "Couldn't open File Explorer: {}",
        "Impossible d'ouvrir l'Explorateur : {}",
    ),
    // About
    ("Version {}", "Version {}"),
    (
        "A Notepad-style Markdown editor for Windows.",
        "Un bloc-notes Markdown pour Windows.",
    ),
    ("License", "Licence"),
    ("Third-party notices", "Composants utilisés"),
    (
        "Settings are saved in:",
        "Les réglages sont enregistrés dans :",
    ),
    ("(no settings folder)", "(aucun dossier)"),
    ("Show in File Explorer", "Afficher dans l'Explorateur"),
    ("Reset settings…", "Réinitialiser les réglages…"),
    ("Reset settings?", "Réinitialiser les réglages ?"),
    (
        "Theme, zoom, panels and the other settings go back to their defaults. Your files and open tabs are not changed.",
        "Le thème, le zoom et les autres réglages reviennent à leur valeur d'origine. Tes fichiers et tes onglets ne changent pas.",
    ),
    ("Reset", "Réinitialiser"),
    // File types
    ("File types", "Types de fichiers"),
    (
        "MdNotePad can now open .md, .markdown and .txt files.",
        "MdNotePad peut maintenant ouvrir les fichiers .md, .markdown et .txt.",
    ),
    (
        "Windows does not let apps make themselves the default. In the Settings page that just opened, choose MdNotePad for .md (and .markdown) and .txt files.",
        "Windows demande que tu confirmes toi-même : dans la page qui vient de s'ouvrir, choisis MdNotePad pour .md (et .markdown) et .txt.",
    ),
    (
        "Windows does not let apps make themselves the default. Open Settings > Apps > Default apps > MdNotePad and choose it for .md (and .markdown) and .txt files.",
        "Windows demande que tu confirmes toi-même : ouvre Paramètres > Applications > Applications par défaut > MdNotePad et choisis-le pour .md (et .markdown) et .txt.",
    ),
    (
        "MdNotePad is no longer registered for .md, .markdown and .txt files. If it was the default, Windows asks which app to use the next time you open one.",
        "MdNotePad n'est plus associé aux fichiers .md, .markdown et .txt. S'il était l'application par défaut, Windows demandera laquelle utiliser.",
    ),
    (
        "MdNotePad is the default app for .md, .markdown and .txt files.",
        "MdNotePad est l'application par défaut pour les fichiers .md, .markdown et .txt.",
    ),
    ("Default app now:", "Application par défaut actuelle :"),
    (
        "Could not register MdNotePad for .md and .txt files.\n\n{}",
        "Impossible d'associer MdNotePad aux fichiers .md et .txt.\n\n{}",
    ),
    (
        "Could not remove the .md file association.\n\n{}",
        "Impossible de retirer l'association des fichiers .md.\n\n{}",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// The string literal that starts at `source` (after its quote).
    fn literal(source: &str) -> String {
        let mut out = String::new();
        let mut chars = source.chars();
        while let Some(c) = chars.next() {
            match c {
                '"' => break,
                '\\' => match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('\n') => {
                        let rest = chars.as_str().trim_start();
                        chars = rest.chars();
                    }
                    Some(c) => out.push(c),
                    None => break,
                },
                c => out.push(c),
            }
        }
        out
    }

    /// Every text the code hands to the interface has its French.
    #[test]
    fn every_text_is_translated() {
        const CALLS: [&str; 7] = [
            "tr(",
            "trf(",
            "menu_item(ui,",
            "menu_toggle(ui,",
            "submenu(ui,",
            "caption(ui,",
            "plain_row(ui,",
        ];
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut texts = Vec::new();
        for folder in [root.clone(), root.join("nav")] {
            for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
                let path = entry.path();
                let name = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                let skipped = name.ends_with("_tests.rs")
                    || name.starts_with("explorer")
                    || name == "lang.rs"
                    || path.extension().is_none_or(|ext| ext != "rs");
                if skipped {
                    continue;
                }
                let source = std::fs::read_to_string(&path).unwrap_or_default();
                let source = source.replace("\r\n", "\n");
                // Up to the file's tests (`main.rs` names test files further up).
                let end = source
                    .match_indices("\n#[cfg(test)]\nmod ")
                    .find(|(at, _)| {
                        let line = source[at + 18..].lines().next();
                        line.is_some_and(|line| line.ends_with('{'))
                    })
                    .map_or(source.len(), |(at, _)| at);
                let code = &source[..end];
                for call in CALLS {
                    for (at, _) in code.match_indices(call) {
                        let joined =
                            code[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_');
                        let rest = code[at + call.len()..].trim_start();
                        if !joined && let Some(text) = rest.strip_prefix('"') {
                            texts.push((name.clone(), literal(text)));
                        }
                    }
                }
            }
        }
        assert!(texts.len() > 100, "{}", texts.len());
        for (label, _) in crate::menu::EDIT_MENU_GROUPS.concat() {
            texts.push(("menu".to_owned(), label.to_owned()));
        }
        for (label, _) in crate::windows_integration::WINDOWS_MENU_ITEMS {
            texts.push(("windows".to_owned(), label.to_owned()));
        }
        texts.push(("about".to_owned(), crate::about::ABOUT_TITLE.to_owned()));
        for cmd in crate::format_toolbar::LIST_COMMANDS
            .iter()
            .chain(&crate::format_toolbar::INLINE_COMMANDS)
            .chain(&crate::format_toolbar::INSERT_COMMANDS)
        {
            let label = crate::format_toolbar::command_label(*cmd);
            texts.push(("toolbar".to_owned(), label.to_owned()));
        }
        for theme in crate::ui_style::ThemeChoice::ALL {
            texts.push(("theme".to_owned(), theme.label().to_owned()));
        }
        let missing: Vec<_> = texts
            .iter()
            .filter(|(_, text)| french(text).is_none())
            .collect();
        assert!(missing.is_empty(), "{missing:#?}");
    }

    #[test]
    fn translations_take_the_same_values() {
        for (index, (english, french)) in FRENCH.iter().enumerate() {
            assert_eq!(
                english.matches("{}").count(),
                french.matches("{}").count(),
                "{english}"
            );
            assert!(
                !FRENCH[..index].iter().any(|(other, _)| other == english),
                "{english} twice"
            );
        }
        assert_eq!(fill("Ligne {}, col. {}", &[&3, &"x"]), "Ligne 3, col. x");
        assert_eq!(french_keys("Ctrl+Shift+Enter"), "Ctrl+Maj+Entrée");
    }
}
