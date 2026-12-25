//! Cosmetic filtering: the style sheet a page gets from the lists' hide
//! selectors, generic and site-specific, and the procedural filters its
//! page script runs (threat model 5.7), sent through the bridge.

use std::collections::HashSet;

use crate::Lists;

/// Selectors in one sheet (specific, or generic) at most; the rest are
/// dropped. EasyList's generic ones alone are about 13 000.
const MAX_SELECTORS: usize = 60_000;
/// Procedural filters for one page at most, and the longest one kept.
pub const MAX_PROCEDURAL: usize = 2000;
pub const MAX_PROCEDURAL_BYTES: usize = 4096;

/// The classes and ids that start generic hide selectors (`##.ad`,
/// `###banner > div`): adblock finds generic rules by them.
pub fn generic_keys(rules: &[&str]) -> (Vec<String>, Vec<String>) {
    let mut classes = HashSet::new();
    let mut ids = HashSet::new();
    for rule in rules {
        let Some(selector) = rule.strip_prefix("##") else {
            continue;
        };
        let (set, rest) = match selector.as_bytes().first() {
            Some(b'.') => (&mut classes, &selector[1..]),
            Some(b'#') => (&mut ids, &selector[1..]),
            _ => continue,
        };
        let end = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
            .unwrap_or(rest.len());
        if end > 0 {
            set.insert(rest[..end].to_owned());
        }
    }
    (classes.into_iter().collect(), ids.into_iter().collect())
}

/// What a page gets: the CSS hiding what the lists hide on `url` (empty
/// when nothing is) and its procedural filters (adblock's JSON), capped.
/// Generic selectors are left out where the lists say `generichide`, and
/// rebuilt without the page's exceptions where it has any.
pub fn for_page(lists: &Lists, url: &str) -> (String, Vec<String>) {
    let resources = lists.engine().url_cosmetic_resources(url);
    let specific: Vec<String> = resources.hide_selectors.into_iter().collect();
    let mut css = sheet(&specific);
    let rebuilt;
    let generic = if resources.generichide {
        ""
    } else if resources.exceptions.is_empty() {
        lists.generic_css()
    } else {
        let (classes, ids) = lists.generic_keys();
        rebuilt = sheet(&lists.engine().hidden_class_id_selectors(
            classes,
            ids,
            &resources.exceptions,
        ));
        &rebuilt
    };
    if !css.is_empty() && !generic.is_empty() {
        css.push('\n');
    }
    css.push_str(generic);
    let mut procedural: Vec<String> = resources
        .procedural_actions
        .into_iter()
        .filter(|f| f.len() <= MAX_PROCEDURAL_BYTES)
        .collect();
    procedural.sort_unstable();
    procedural.truncate(MAX_PROCEDURAL);
    (css, procedural)
}

/// Whether a list rule is a scriptlet rule or exception (`##+js(`,
/// `#@#+js(`): those run in the renderer, not the browser's engine.
pub(crate) fn is_scriptlet(rule: &str) -> bool {
    rule.contains("##+js(") || rule.contains("#@#+js(")
}

/// One `display: none` rule per selector, so a selector the engine cannot
/// parse voids only its own rule. Selectors that could escape the rule (`{`,
/// `}`, `<`) are dropped.
pub(crate) fn sheet(selectors: &[String]) -> String {
    let mut kept: Vec<&str> = selectors
        .iter()
        .map(String::as_str)
        .filter(|s| !s.contains(['{', '}', '<']))
        .collect();
    kept.sort_unstable();
    kept.truncate(MAX_SELECTORS);
    kept.iter()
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
        let (css, _) = for_page(&lists, "https://example.com/");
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
        assert!(for_page(&lists, "https://other.example/").0.is_empty());
        Ok(())
    }
}
