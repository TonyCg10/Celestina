//! Bracket pairing across lines, skipping brackets inside strings and comments.

use std::ops::Range;

use crate::{Lines, Role};

/// How far a partner is looked for, in bytes either way. Past it a bracket
/// pairs with nothing, so the caret never waits on a minified megabyte.
pub const BRACKET_SCAN_BOUND: usize = 100_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BracketPair {
    pub bracket: (usize, usize),
    pub partner: (usize, usize),
}

fn partner_of(byte: u8) -> Option<(u8, bool)> {
    match byte {
        b'(' => Some((b')', true)),
        b'[' => Some((b']', true)),
        b'{' => Some((b'}', true)),
        b')' => Some((b'(', false)),
        b']' => Some((b'[', false)),
        b'}' => Some((b'{', false)),
        _ => None,
    }
}

// Per-line role spans, asked for only on lines where a bracket is met.
struct Quoted<F: FnMut(usize) -> Vec<(Range<usize>, Role)>> {
    roles: F,
    line: usize,
    spans: Option<Vec<(Range<usize>, Role)>>,
}

impl<F: FnMut(usize) -> Vec<(Range<usize>, Role)>> Quoted<F> {
    fn at(&mut self, line: usize, byte: usize) -> bool {
        if self.spans.is_none() || self.line != line {
            self.spans = Some((self.roles)(line));
            self.line = line;
        }
        self.spans.iter().flatten().any(|(range, role)| {
            range.contains(&byte) && matches!(role, Role::String | Role::Comment)
        })
    }
}

/// The partner of the bracket at `at` (line, byte), found by depth across
/// lines. A bracket outside a string or comment skips brackets inside one; a
/// bracket inside one counts everything. `roles(n)` gives line `n`'s spans.
pub fn partner(
    lines: &dyn Lines,
    at: (usize, usize),
    roles: impl FnMut(usize) -> Vec<(Range<usize>, Role)>,
) -> Option<(usize, usize)> {
    let (line, col) = at;
    if line >= lines.len() {
        return None;
    }
    let bracket = *lines.line(line).as_bytes().get(col)?;
    let (wanted, forward) = partner_of(bracket)?;
    let mut quoted = Quoted {
        roles,
        line: usize::MAX,
        spans: None,
    };
    let inside = quoted.at(line, col);
    let mut depth = 0usize;
    let mut walked = 0usize;
    let mut scan = |l: usize, c: usize, quoted: &mut Quoted<_>| -> Option<bool> {
        let byte = *lines.line(l).as_bytes().get(c)?;
        if byte != bracket && byte != wanted {
            return Some(false);
        }
        if !inside && quoted.at(l, c) {
            return Some(false);
        }
        if byte == bracket {
            depth += 1;
        } else if depth == 0 {
            return Some(true);
        } else {
            depth -= 1;
        }
        Some(false)
    };
    if forward {
        let mut l = line;
        let mut c = col + 1;
        while l < lines.len() {
            let width = lines.line(l).len();
            while c < width {
                if walked >= BRACKET_SCAN_BOUND {
                    return None;
                }
                walked += 1;
                if scan(l, c, &mut quoted) == Some(true) {
                    return Some((l, c));
                }
                c += 1;
            }
            l += 1;
            c = 0;
            walked += 1;
        }
    } else {
        let mut l = line;
        let mut c = col;
        loop {
            while c > 0 {
                c -= 1;
                if walked >= BRACKET_SCAN_BOUND {
                    return None;
                }
                walked += 1;
                if scan(l, c, &mut quoted) == Some(true) {
                    return Some((l, c));
                }
            }
            if l == 0 {
                break;
            }
            l -= 1;
            c = lines.line(l).len();
            walked += 1;
        }
    }
    None
}

/// The pair beside a caret at `caret` (line, byte): the bracket after it is
/// tried before the one before it, and the first that has a partner wins.
pub fn pair_at_caret(
    lines: &dyn Lines,
    caret: (usize, usize),
    mut roles: impl FnMut(usize) -> Vec<(Range<usize>, Role)>,
) -> Option<BracketPair> {
    let (line, col) = caret;
    let before = lines
        .line(line)
        .get(..col)
        .and_then(|head| head.char_indices().next_back())
        .map(|(i, _)| i);
    [Some(col), before].into_iter().flatten().find_map(|c| {
        partner(lines, (line, c), &mut roles).map(|p| BracketPair {
            bracket: (line, c),
            partner: p,
        })
    })
}
