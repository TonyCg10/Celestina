//! Text that comes from greetd and is shown on screen.

/// Longest text, in characters, that greetd may put on the screen.
pub const MAX_TEXT_CHARS: usize = 512;

/// Make hostile text safe to show: drop every control character (newline and tab
/// included) and keep at most [`MAX_TEXT_CHARS`] characters.
pub fn sanitize(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(MAX_TEXT_CHARS)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_drops_controls_and_bounds_to_512_chars() {
        assert_eq!(sanitize("a\nb\tc\u{1b}[0m\u{7f}d\u{85}"), "abc[0md");
        let long = "x".repeat(MAX_TEXT_CHARS + 100);
        assert_eq!(sanitize(&long).chars().count(), MAX_TEXT_CHARS);
        let wide = "\u{f1}".repeat(MAX_TEXT_CHARS + 1);
        assert_eq!(sanitize(&wide).chars().count(), MAX_TEXT_CHARS);
        assert_eq!(sanitize(""), "");
    }
}
