//! BER-8 parity cases: rule classes uBlock Origin applies by default, each
//! checked against Berilo's blocker on a local fixture.

use std::sync::Arc;

use berilo_blocker::{cosmetic, lists, Blocker, Kind, Lists, Verdict};

const FIXTURE: &str = include_str!("fixtures/parity.txt");
const PAGE: &str = "https://site.example/";

fn lists() -> Result<Lists, lists::ListError> {
    Ok(Lists::build(&lists::prepare(FIXTURE.as_bytes(), 0)?, &[]))
}

#[test]
fn tracker_host_blocked() -> Result<(), lists::ListError> {
    let blocker = Blocker::new(Arc::new(lists()?));
    assert!(blocker.blocks("https://tracker.example/p.js", PAGE, Kind::Script));
    assert!(!blocker.blocks("https://firefox-only.example/p.js", PAGE, Kind::Script));
    assert!(blocker.blocks("https://files.example/payload/a.exe", PAGE, Kind::Other));
    Ok(())
}

#[test]
fn important_beats_exception() -> Result<(), lists::ListError> {
    let blocker = Blocker::new(Arc::new(lists()?));
    assert!(blocker.blocks("https://cdn.ads.example/a.js", PAGE, Kind::Script));
    Ok(())
}

#[test]
fn generic_cosmetics_hide() -> Result<(), lists::ListError> {
    let lists = lists()?;
    let css = cosmetic::for_page(&lists, PAGE).0;
    for selector in [".ad-banner", "#sponsor-box", ".promo > .slot"] {
        assert!(css.contains(&format!("{selector} {{")), "{selector}: {css}");
    }
    let shop = cosmetic::for_page(&lists, "https://shop.example/").0;
    assert!(
        !shop.contains(".ad-banner {") && shop.contains("#sponsor-box {"),
        "{shop}"
    );
    assert!(cosmetic::for_page(&lists, "https://news.example/")
        .0
        .is_empty());
    Ok(())
}

#[test]
fn procedural_filters_reach_page() -> Result<(), lists::ListError> {
    let lists = lists()?;
    let filters = cosmetic::for_page(&lists, "https://forum.example/t/1").1;
    assert_eq!(filters.len(), 2, "{filters:?}");
    assert!(filters
        .iter()
        .any(|f| f.contains("has-text") && f.contains("Sponsored")));
    assert!(filters.iter().any(|f| f.contains("remove")));
    assert!(cosmetic::for_page(&lists, PAGE).1.is_empty());
    Ok(())
}

#[test]
fn removeparam_rewrites_documents() -> Result<(), lists::ListError> {
    let blocker = Blocker::new(Arc::new(lists()?));
    let url = "https://shop.example/item?id=7&utm_source=mail";
    assert_eq!(
        blocker.verdict(url, PAGE, Kind::Document),
        Verdict::Rewrite("https://shop.example/item?id=7".to_owned())
    );
    assert_eq!(
        blocker.verdict("https://shop.example/item?id=7", PAGE, Kind::Document),
        Verdict::Allow
    );
    Ok(())
}

#[test]
fn scriptlet_rules_kept_for_the_page() -> Result<(), lists::ListError> {
    let lists = lists()?;
    assert_eq!(
        &**lists.page_rules(),
        "youtube.com##+js(json-prune, playerResponse.adPlacements)"
    );
    Ok(())
}

#[test]
fn youtube_scriptlet_injected() -> Result<(), lists::ListError> {
    use berilo_blocker::page::PageEngine;
    use berilo_engine::cef::page_rules::{PageScript, PageScripts};
    let lists = lists()?;
    let page = PageEngine::default();
    page.load(lists.page_rules());
    let (decided, script) = page.script("https://www.youtube.com/watch?v=x", "");
    assert_eq!(decided, PageScript::Ran);
    let script = script.unwrap_or_default();
    assert!(
        script.contains("function jsonPrune(") && script.contains("playerResponse.adPlacements")
    );
    Ok(())
}
