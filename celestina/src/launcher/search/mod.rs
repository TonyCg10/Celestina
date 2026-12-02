//! The launcher's search sources: the mode commands, open windows, switches
//! by name, the web search URL, the clipboard previews (CEL-I-028), the
//! files worker and the emoji table (CEL-I-030). Each is a pure module that
//! turns a query and borrowed state into typed hits; only the files source
//! owns a thread, which [`super::lookup`] drives.

pub mod actions;
pub mod clip;
pub mod emoji;
pub mod emoji_es;
pub mod files;
pub mod web;
pub mod windows;

use celestina_shell::launcher::fold;

/// The most characters of a window title, a file name or a query that any
/// source reads: hostile input costs one bounded fold per keystroke.
pub const MAX_TEXT: usize = 256;

/// The most terms a query is split into.
const MAX_TERMS: usize = 8;

/// A search the launcher enters with a command (`/b`, `/n`, `/p`, `/e`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mode {
    Files,
    Web,
    Clipboard,
    Emoji,
}

impl Mode {
    /// Every mode, in the order the launcher lists them.
    pub const ALL: [Mode; 4] = [Mode::Files, Mode::Web, Mode::Clipboard, Mode::Emoji];

    /// The command's letter, lowercase.
    #[must_use]
    pub fn letter(self) -> char {
        match self {
            Mode::Files => 'b',
            Mode::Web => 'n',
            Mode::Clipboard => 'p',
            Mode::Emoji => 'e',
        }
    }

    /// The semantic icon of the mode's chip and row.
    #[must_use]
    pub fn icon(self) -> &'static str {
        match self {
            Mode::Files => "folder",
            Mode::Web => "globe",
            Mode::Clipboard => "clipboard-paste",
            Mode::Emoji => "smile",
        }
    }

    fn from_letter(letter: char) -> Option<Mode> {
        let letter = letter.to_ascii_lowercase();
        Mode::ALL.into_iter().find(|mode| mode.letter() == letter)
    }
}

/// The mode `text` enters and the query after it: `text` starts with `/`,
/// one mode letter in either case and one space. The rest is returned as it
/// was typed.
#[must_use]
pub fn enter(text: &str) -> Option<(Mode, &str)> {
    let mut chars = text.strip_prefix('/')?.chars();
    let mode = Mode::from_letter(chars.next()?)?;
    let rest = chars.as_str().strip_prefix(' ')?;
    Some((mode, rest))
}

/// The modes a trimmed query that starts with `/` names so far: those whose
/// `/letter` starts with it, in either case. `/` alone names all four; a query that
/// is not a command names none.
#[must_use]
pub fn modes_for(query: &str) -> Vec<Mode> {
    let typed = query.trim();
    if !typed.starts_with('/') {
        return Vec::new();
    }
    // Case only, as `enter` reads the letter: an accented letter is no mode.
    let typed = typed.to_ascii_lowercase();
    Mode::ALL
        .into_iter()
        .filter(|mode| format!("/{}", mode.letter()).starts_with(&typed))
        .collect()
}

/// `text` as one row can show it, at most [`MAX_TEXT`] characters: every
/// control character (a line break, a lone carriage return, a tab) is a
/// space, and the bidirectional overrides and isolates, which would let a
/// name show another order than it has, are dropped.
#[must_use]
pub fn flat(text: &str) -> String {
    text.chars()
        .filter(|character| !is_bidi_control(*character))
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .take(MAX_TEXT)
        .collect()
}

fn is_bidi_control(character: char) -> bool {
    matches!(character, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// The first line of `text` that is not blank, as [`flat`] gives it.
#[must_use]
pub fn bounded(text: &str) -> String {
    flat(
        text.lines()
            .find(|line| !line.trim().is_empty())
            .unwrap_or(""),
    )
}

/// The terms of `query`: folded with the launcher's own fold, split on what
/// is not alphanumeric, at most eight, each read from the first
/// [`MAX_TEXT`] characters.
#[must_use]
pub fn terms(query: &str) -> Vec<String> {
    let cut: String = query.chars().take(MAX_TEXT).collect();
    fold(&cut)
        .split(|character: char| !character.is_alphanumeric())
        .filter(|term| !term.is_empty())
        .take(MAX_TERMS)
        .map(str::to_owned)
        .collect()
}

/// Whether `folded_text` holds every one of `terms` (vacuously for none).
#[must_use]
pub fn has_terms(folded_text: &str, terms: &[String]) -> bool {
    terms.iter().all(|term| folded_text.contains(term.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_letter_and_a_space_enter_a_mode() {
        assert_eq!(enter("/b report"), Some((Mode::Files, "report")));
        assert_eq!(enter("/B "), Some((Mode::Files, "")));
        assert_eq!(enter("/N  two  "), Some((Mode::Web, " two  ")));
        assert_eq!(enter("/p x"), Some((Mode::Clipboard, "x")));
        assert_eq!(enter("/E x"), Some((Mode::Emoji, "x")));
    }

    #[test]
    fn anything_else_does_not_enter_a_mode() {
        for text in ["/b", "/bandeja ", " /b x", "/x y", "", "/", "b x", "/b\tx"] {
            assert_eq!(enter(text), None, "{text:?}");
        }
    }

    #[test]
    fn a_slash_lists_the_modes_that_start_so() {
        assert_eq!(modes_for("/"), Mode::ALL);
        assert_eq!(modes_for("  /  "), Mode::ALL);
        assert_eq!(modes_for("/b"), [Mode::Files]);
        assert_eq!(modes_for("/B"), [Mode::Files]);
        assert!(modes_for("/ba").is_empty());
        assert!(modes_for("b").is_empty());
        assert!(modes_for("").is_empty());
    }

    #[test]
    fn a_mode_has_its_letter_and_icon() {
        let letters: Vec<char> = Mode::ALL.iter().map(|mode| mode.letter()).collect();
        assert_eq!(letters, ['b', 'n', 'p', 'e']);
        let icons: Vec<&str> = Mode::ALL.iter().map(|mode| mode.icon()).collect();
        assert_eq!(icons, ["folder", "globe", "clipboard-paste", "smile"]);
    }

    #[test]
    fn bounded_keeps_the_first_line_and_cuts_it() {
        let long = "\u{1f600}".repeat(10_000);
        assert_eq!(bounded(&long).chars().count(), MAX_TEXT);
        assert_eq!(bounded("one\ntwo"), "one");
        assert_eq!(bounded("one\r\ntwo"), "one");
        assert_eq!(bounded("\n\none\ntwo"), "one");
        assert_eq!(bounded(""), "");
        assert_eq!(bounded("a\rb\tc"), "a b c");
        assert_eq!(flat("pho\u{202e}to\nx"), "photo x");
    }

    #[test]
    fn terms_are_folded_split_and_at_most_eight() {
        assert_eq!(terms("  \u{c1}pple, Big-house "), ["apple", "big", "house"]);
        assert!(terms("  ...  ").is_empty());
        assert_eq!(terms("a b c d e f g h i j k").len(), 8);
        assert_eq!(terms(&"x".repeat(10_000))[0].chars().count(), MAX_TEXT);
    }

    #[test]
    fn a_text_has_terms_when_it_holds_every_one() {
        let terms = terms("foo bar");
        assert!(has_terms("a foo and a bar", &terms));
        assert!(!has_terms("only foo", &terms));
        assert!(has_terms("anything", &[]));
    }
}
