//! uBlock Origin's scriptlets at document start (threat model 5.7): the
//! renderer's page engine, built from the scriptlet rules a browser carries
//! and the bundled resources, and the browser side that hands them out.

use std::{
    collections::HashSet,
    hash::{DefaultHasher, Hash, Hasher},
    sync::{Arc, Mutex},
};

use adblock::{lists::ParseOptions, Engine, FilterSet};
use berilo_core::site;
use berilo_engine::cef::page_rules::{PageScript, PageScripts, PageSource};

use crate::{ensure_resolver, resources, Blocker};

/// The renderer's page engine; one per process, set before `run_subprocess`.
#[derive(Default)]
pub struct PageEngine {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    /// Hash of the rules the engine was built from: browsers in one process
    /// usually carry the same text.
    rules: Option<u64>,
    engine: Option<Engine>,
    off: HashSet<String>,
}

/// An adblock engine with only the scriptlet rules and the bundled resources.
pub fn build(rules: &str) -> Engine {
    ensure_resolver();
    let mut set = FilterSet::new(false);
    let _ = set.add_filter_list(rules.to_owned(), ParseOptions::default());
    let mut engine = Engine::new_with_filter_set(set);
    engine.use_resources(resources::bundled());
    engine
}

fn site_key(url: &str) -> Option<String> {
    site::site_of(&url::Url::parse(url).ok()?)
}

impl PageScripts for PageEngine {
    fn load(&self, rules: &str) {
        let mut hasher = DefaultHasher::new();
        rules.hash(&mut hasher);
        let hash = hasher.finish();
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        if state.rules != Some(hash) {
            state.engine = Some(build(rules));
            state.rules = Some(hash);
        }
    }

    fn set_off(&self, off: &[String]) {
        if let Ok(mut state) = self.state.lock() {
            state.off = off.iter().cloned().collect();
        }
    }

    fn script(&self, url: &str, top: &str) -> (PageScript, Option<String>) {
        let Ok(state) = self.state.lock() else {
            return (PageScript::Nothing, None);
        };
        let Some(engine) = &state.engine else {
            return (PageScript::Nothing, None);
        };
        let script = engine.url_cosmetic_resources(url).injected_script;
        if script.trim().is_empty() {
            return (PageScript::Nothing, None);
        }
        let shield_page = if top.is_empty() { url } else { top };
        let off = site_key(shield_page).is_some_and(|s| state.off.contains(&s));
        if off {
            (PageScript::Skipped, None)
        } else {
            (PageScript::Ran, Some(script))
        }
    }
}

/// The browser process's rules and shield, from the blocker.
pub struct Source(pub Arc<Blocker>);

impl PageSource for Source {
    fn rules(&self) -> (u64, Arc<str>) {
        self.0.page_rules()
    }

    fn shield(&self) -> (u64, Vec<String>) {
        self.0.shield()
    }

    fn is_off(&self, top: &str) -> bool {
        url::Url::parse(top).is_ok_and(|u| self.0.site_off(&u))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULES: &str = "youtube.com##+js(json-prune, playerResponse.adPlacements)\n\
        example.org##+js(set-constant, ads, false)\nshop.example.org#@#+js()\n";

    #[test]
    fn frame_gets_its_scriptlets() {
        let page = PageEngine::default();
        page.load(RULES);
        let (decided, script) = page.script("https://www.youtube.com/watch?v=x", "");
        assert_eq!(decided, PageScript::Ran);
        assert!(script.is_some_and(|s| s.contains("function jsonPrune(")));
        assert_eq!(
            page.script("https://other.example/", "").0,
            PageScript::Nothing
        );
        assert_eq!(
            page.script("https://shop.example.org/", "").0,
            PageScript::Nothing,
            "a site exception turns them off"
        );
    }

    #[test]
    fn shield_off_skips() {
        let page = PageEngine::default();
        page.load(RULES);
        page.set_off(&["https://youtube.com".to_owned()]);
        assert_eq!(
            page.script("https://www.youtube.com/", "").0,
            PageScript::Skipped
        );
        page.set_off(&[]);
        assert_eq!(
            page.script("https://www.youtube.com/", "").0,
            PageScript::Ran
        );
        page.set_off(&["https://news.example".to_owned()]);
        assert_eq!(
            page.script("https://www.youtube.com/embed/x", "https://news.example/a")
                .0,
            PageScript::Skipped,
            "the top site's shield counts in frames"
        );
        page.set_off(&["https://youtube.com".to_owned()]);
        assert_eq!(
            page.script("https://www.youtube.com/embed/x", "https://news.example/a")
                .0,
            PageScript::Ran,
            "an embedded site's shield does not, when the top is seen"
        );
    }
}
