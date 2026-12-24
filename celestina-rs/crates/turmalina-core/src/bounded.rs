//! Text bounds for device and compositor strings: names are cut before they are stored or sent.

/// Longest device, host, control or maker name, in bytes.
pub const NAME_MAX: usize = 64;

/// `s` cut to at most `max` bytes, never inside a character.
pub fn text(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_string();
    }
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuts_on_char_boundary() {
        assert_eq!(text("abc", 8), "abc");
        assert_eq!(text("\u{f1}and\u{fa}", 2), "\u{f1}");
        assert_eq!(text("\u{f1}and\u{fa}", 1), "");
    }
}
