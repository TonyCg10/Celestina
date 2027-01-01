//! Type-ahead of a folder or list: which name the characters typed jump to
//! (the closest one: its start, else its middle; one second pause; a
//! repeated letter rotates).
#![forbid(unsafe_code)]

use std::time::{Duration, Instant};

/// A pause this long forgets what was typed.
pub const PAUSE: Duration = Duration::from_secs(1);

/// What has been typed on a list so far.
#[derive(Clone, Debug, Default)]
pub struct TypeAhead {
    typed: String,
    at: Option<Instant>,
}

impl TypeAhead {
    /// Whether a character typed at `now` would add to what is typed.
    pub fn typing(&self, now: Instant) -> bool {
        self.at
            .is_some_and(|at| now.saturating_duration_since(at) < PAUSE)
    }

    /// The index in `names`, in the order shown, that typing `c` at `now`
    /// goes to; `cursor` is the selected one. Case and accents do not count
    /// (n with a tilde is its own letter). Characters typed within [`PAUSE`] of each
    /// other make one prefix, and the cursor stays while it still matches;
    /// one character, typed once or again and again, goes to the first name
    /// it starts, or to the next one after a cursor already on one. When no
    /// name starts with two or more characters, a name holding them in its
    /// middle counts. `None` when no name matches.
    pub fn typed<S: AsRef<str>>(
        &mut self,
        c: char,
        now: Instant,
        cursor: Option<usize>,
        names: &[S],
    ) -> Option<usize> {
        if !self.typing(now) {
            self.typed.clear();
        }
        self.at = Some(now);
        self.typed.push_str(&folded(c.encode_utf8(&mut [0; 4])));
        let first = self.typed.chars().next()?;
        let rotates = self.typed.chars().all(|c| c == first);
        let prefix = if rotates {
            first.to_string()
        } else {
            self.typed.clone()
        };
        let names: Vec<String> = names.iter().map(|n| folded(n.as_ref())).collect();
        let starts = names.iter().any(|name| name.starts_with(&prefix));
        let middle = !starts && prefix.chars().nth(1).is_some();
        let matches = |i: &usize| {
            let name = names.get(*i);
            name.is_some_and(|n| n.starts_with(&prefix) || middle && n.contains(&prefix))
        };
        match cursor.filter(matches) {
            Some(at) if rotates => (at + 1..names.len()).chain(0..=at).find(matches),
            Some(at) => Some(at),
            None => (0..names.len()).find(matches),
        }
    }
}

/// `text` as it is compared: lowercase, without the accents of Latin letters,
/// precomposed or combining.
fn folded(text: &str) -> String {
    text.to_lowercase()
        // A decomposed n with a tilde is that letter, not an n.
        .replace("n\u{303}", "\u{f1}")
        .chars()
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .map(|c| match c {
            '\u{e1}' | '\u{e0}' | '\u{e2}' | '\u{e4}' | '\u{e3}' | '\u{e5}' => 'a',
            '\u{e9}' | '\u{e8}' | '\u{ea}' | '\u{eb}' => 'e',
            '\u{ed}' | '\u{ec}' | '\u{ee}' | '\u{ef}' => 'i',
            '\u{f3}' | '\u{f2}' | '\u{f4}' | '\u{f6}' | '\u{f5}' => 'o',
            '\u{fa}' | '\u{f9}' | '\u{fb}' | '\u{fc}' => 'u',
            '\u{e7}' => 'c',
            other => other,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAMES: [&str; 5] = ["\u{c1}lbum", "fax", "Fotos", "informe 2", "zeta"];

    #[test]
    fn a_prefix_grows_until_the_pause() {
        let (mut ahead, now) = (TypeAhead::default(), Instant::now());
        assert_eq!(ahead.typed('f', now, None, &NAMES), Some(1));
        assert_eq!(ahead.typed('O', now, Some(1), &NAMES), Some(2));
        assert_eq!(ahead.typed('x', now, Some(2), &NAMES), None);
        assert_eq!(ahead.typed('z', now + PAUSE, Some(2), &NAMES), Some(4));
    }

    #[test]
    fn a_decomposed_enye_is_still_one() {
        let (mut ahead, now) = (TypeAhead::default(), Instant::now());
        assert_eq!(ahead.typed('\u{f1}', now, None, &["n\u{303}u"]), Some(0));
        assert!(ahead.typing(now) && !ahead.typing(now + PAUSE));
    }

    #[test]
    fn the_middle_of_a_name_counts_when_no_start_does() {
        let (mut ahead, now) = (TypeAhead::default(), Instant::now());
        // One character names initials only.
        assert_eq!(ahead.typed('r', now, None, &NAMES), None);
        assert_eq!(ahead.typed('m', now, None, &NAMES), Some(3));
    }

    #[test]
    fn a_repeated_letter_rotates() {
        let (mut ahead, now) = (TypeAhead::default(), Instant::now());
        assert_eq!(ahead.typed('f', now, Some(4), &NAMES), Some(1));
        assert_eq!(ahead.typed('f', now, Some(1), &NAMES), Some(2));
        assert_eq!(ahead.typed('f', now, Some(2), &NAMES), Some(1));
        assert_eq!(ahead.typed('f', now + PAUSE, Some(1), &NAMES), Some(2));
    }

    #[test]
    fn accents_do_not_count() {
        let (mut ahead, now) = (TypeAhead::default(), Instant::now());
        assert_eq!(ahead.typed('a', now, None, &NAMES), Some(0));
        assert_eq!(
            ahead.typed('a', now + PAUSE, None, &["A\u{301}gil"]),
            Some(0)
        );
        assert_eq!(
            ahead.typed('n', now + PAUSE + PAUSE, None, &["\u{f1}u"]),
            None
        );
    }
}
