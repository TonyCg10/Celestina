//! Cosmetic filtering: the style sheet a page gets from the lists' hide
//! selectors (threat model 5.7), injected through the bridge (chunk 12).

use adblock::Engine;

/// Selectors in one style sheet at most; the rest are dropped.
const MAX_SELECTORS: usize = 5000;

/// The CSS hiding what the lists hide on `url`; empty when nothing is.
/// Selectors that could escape the rule (`{`, `}`, `<`) are dropped. One
/// rule per selector: a selector the engine cannot parse voids only its own
/// rule, not the whole list.
pub fn hiding_css(engine: &Engine, url: &str) -> String {
    let resources = engine.url_cosmetic_resources(url);
    let mut selectors: Vec<&str> = resources
        .hide_selectors
        .iter()
        .map(String::as_str)
        .filter(|s| !s.contains(['{', '}', '<']))
        .take(MAX_SELECTORS)
        .collect();
    selectors.sort_unstable();
    selectors
        .iter()
        .map(|s| format!("{s} {{ display: none !important; }}"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{lists, Lists};

    #[test]
    fn hide_rules_become_display_none() -> Result<(), Box<dyn std::error::Error>> {
        let rules = lists::prepare(
            b"example.com##.banner\nexample.com##div{}x\nexample.com##:bogus(\n",
            0,
        )?;
        let lists = Lists::build(&rules, &[]);
        let css = hiding_css(lists.engine(), "https://example.com/");
        assert!(
            css.contains(".banner { display: none !important; }"),
            "{css}"
        );
        assert!(
            css.lines()
                .all(|l| l.matches('{').count() == 1 && l.ends_with('}')),
            "one rule per selector: {css}"
        );
        assert!(css.ends_with("{ display: none !important; }"));
        assert!(!css.contains("div{}"));
        assert!(hiding_css(lists.engine(), "https://other.example/").is_empty());
        Ok(())
    }
}
