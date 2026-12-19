//! Search in a page's text: case-insensitive substring hits as ranges of
//! characters, whitespace runs and line ends matching one space.

use std::ops::Range;

use crate::text::PageText;

/// Lower case, with every whitespace character a plain space.
fn fold(ch: char, out: &mut Vec<char>) {
    if ch.is_whitespace() {
        out.push(' ');
    } else {
        out.extend(ch.to_lowercase());
    }
}

impl PageText {
    /// Every non-overlapping occurrence of `needle`, in reading order.
    pub fn find(&self, needle: &str) -> Vec<Range<usize>> {
        let mut wanted = Vec::new();
        for (index, word) in needle.split_whitespace().enumerate() {
            if index > 0 {
                wanted.push(' ');
            }
            word.chars().for_each(|ch| fold(ch, &mut wanted));
        }
        if wanted.is_empty() {
            return Vec::new();
        }

        // Each folded character with the page character it came from; the
        // space between two lines comes from none.
        let mut hay: Vec<(char, Option<usize>)> = Vec::new();
        let mut folded = Vec::new();
        for (index, line) in self.lines.iter().enumerate() {
            if index > 0 {
                push(&mut hay, ' ', None);
            }
            for at in line.clone() {
                folded.clear();
                if let Some(c) = self.chars.get(at) {
                    fold(c.ch, &mut folded);
                }
                for &ch in &folded {
                    push(&mut hay, ch, Some(at));
                }
            }
        }

        let mut hits = Vec::new();
        let mut start = 0;
        while start + wanted.len() <= hay.len() {
            let window = &hay[start..start + wanted.len()];
            if window.iter().map(|h| h.0).eq(wanted.iter().copied()) {
                let first = window.iter().find_map(|h| h.1);
                let last = window.iter().rev().find_map(|h| h.1);
                if let (Some(first), Some(last)) = (first, last) {
                    hits.push(first..last + 1);
                }
                start += wanted.len();
            } else {
                start += 1;
            }
        }
        hits
    }
}

/// Adds `ch`, folding a run of spaces into one.
fn push(hay: &mut Vec<(char, Option<usize>)>, ch: char, from: Option<usize>) {
    if ch == ' ' && hay.last().is_some_and(|h| h.0 == ' ') {
        return;
    }
    hay.push((ch, from));
}
