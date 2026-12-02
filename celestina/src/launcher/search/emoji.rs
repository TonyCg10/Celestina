//! The emoji source (CEL-I-030): the table of [`super::emoji_es`] filtered
//! by a query. A query without terms lists the whole table in its order;
//! with terms, the emoji whose name or keywords hold them all, case and
//! accents folded. The table is folded once, on first use.

use std::sync::OnceLock;

use celestina_shell::launcher::fold;

use super::emoji_es::EMOJI;
use super::{has_terms, terms};

/// What separates an entry's name from its keywords.
const NAME_END: &str = " | ";

/// An emoji the query answers: the emoji and its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EmojiHit {
    pub glyph: &'static str,
    pub name: &'static str,
}

/// The folded text of every entry, in the table's order.
fn folded() -> &'static [String] {
    static FOLDED: OnceLock<Vec<String>> = OnceLock::new();
    FOLDED.get_or_init(|| EMOJI.iter().map(|(_, text)| fold(text)).collect())
}

fn hit(entry: &(&'static str, &'static str)) -> EmojiHit {
    let (glyph, text) = *entry;
    EmojiHit {
        glyph,
        name: text.split(NAME_END).next().unwrap_or(text),
    }
}

/// The emoji `query` answers, in the table's order.
#[must_use]
pub fn hits(query: &str) -> Vec<EmojiHit> {
    let terms = terms(query);
    if terms.is_empty() {
        return EMOJI.iter().map(hit).collect();
    }
    EMOJI
        .iter()
        .zip(folded())
        .filter(|(_, text)| has_terms(text, &terms))
        .map(|(entry, _)| hit(entry))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn the_table_is_large_and_has_no_duplicate() {
        assert!(EMOJI.len() > 1000, "{}", EMOJI.len());
        let glyphs: HashSet<&str> = EMOJI.iter().map(|(glyph, _)| *glyph).collect();
        assert_eq!(glyphs.len(), EMOJI.len());
    }

    #[test]
    fn every_entry_has_a_name_and_no_skin_tone() {
        for (glyph, text) in EMOJI {
            assert!(text.contains(NAME_END), "{glyph}");
            assert!(!hit(&(glyph, text)).name.is_empty(), "{glyph}");
            assert!(
                !glyph
                    .chars()
                    .any(|c| ('\u{1f3fb}'..='\u{1f3ff}').contains(&c)),
                "{glyph}"
            );
        }
    }

    #[test]
    fn a_query_without_terms_lists_the_table() {
        assert_eq!(hits("").len(), EMOJI.len());
        assert_eq!(hits(" ... ").len(), EMOJI.len());
    }

    #[test]
    fn a_name_is_found_without_its_accent() {
        // "corazon rojo" in the table carries an accent on its second "o".
        let hits = hits("corazon rojo");
        assert!(hits.iter().any(|hit| hit.glyph == "\u{2764}\u{fe0f}"));
        assert!(hits.iter().all(|hit| !hit.name.contains(NAME_END)));
    }

    #[test]
    fn every_term_must_be_there() {
        assert!(hits("corazon zzqq").is_empty());
    }
}
