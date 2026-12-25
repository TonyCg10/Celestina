//! The request blocker and the phishing and malware engine (threat model
//! 5.7). Both are swapped whole when new lists are parsed (off the UI
//! thread) and read from CEF's IO thread for every request.

pub mod cosmetic;
pub mod lists;
pub mod page;
pub mod resources;
pub mod shorteners;
pub mod update;

use std::{
    collections::HashSet,
    sync::{Arc, Once, RwLock},
};

use adblock::{lists::ParseOptions, request::Request, Engine, FilterSet};
use berilo_core::site;

/// adblock's public suffix lookups go to Berilo's list.
struct Resolver;

impl adblock::url_parser::ResolvesDomain for Resolver {
    fn get_host_domain(&self, host: &str) -> (usize, usize) {
        site::registrable_span(host)
    }

    fn is_public_suffix(&self, domain: &str) -> bool {
        site::is_public_suffix(domain)
    }
}

static RESOLVER: Once = Once::new();

/// adblock panics on a lookup before a resolver is set: every engine is
/// built through here.
pub(crate) fn ensure_resolver() {
    RESOLVER.call_once(|| {
        let _ = adblock::url_parser::set_domain_resolver(Box::new(Resolver));
    });
}

/// What a request is, in adblock's words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Document,
    Subdocument,
    Stylesheet,
    Script,
    Image,
    Font,
    Media,
    Xhr,
    Ping,
    WebSocket,
    Other,
}

impl Kind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Document => "document",
            Self::Subdocument => "subdocument",
            Self::Stylesheet => "stylesheet",
            Self::Script => "script",
            Self::Image => "image",
            Self::Font => "font",
            Self::Media => "media",
            Self::Xhr => "xmlhttprequest",
            Self::Ping => "ping",
            Self::WebSocket => "websocket",
            Self::Other => "other",
        }
    }
}

/// The parsed lists, shared by every profile.
pub struct Lists {
    blocker: Engine,
    phishing: HashSet<String>,
    /// The style sheet of generic hide selectors keyed by a class or id,
    /// for pages without cosmetic exceptions (`cosmetic::for_page`).
    generic_css: String,
    /// The classes and ids those selectors start with, to build the sheet
    /// again for a page with exceptions.
    generic_keys: (Vec<String>, Vec<String>),
    /// Scriptlet rules, one per line: they run in the renderer (`page`),
    /// and every new browser carries them.
    page_rules: Arc<str>,
}

/// What the blocker does with a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Allow,
    Block,
    /// Load this URL instead: the same one without the parameters a
    /// `removeparam` rule takes out.
    Rewrite(String),
}

impl Lists {
    /// Builds both engines from prepared rules (`lists::prepare`).
    pub fn build(blocker_rules: &[String], phishing_rules: &[String]) -> Self {
        ensure_resolver();
        let (page_rules, network_and_style): (Vec<&String>, Vec<&String>) = blocker_rules
            .iter()
            .partition(|r| cosmetic::is_scriptlet(r));
        let mut set = FilterSet::new(false);
        let joined: Vec<&str> = network_and_style.iter().map(|r| r.as_str()).collect();
        let _ = set.add_filter_list(joined.join("\n"), ParseOptions::default());
        let blocker = Engine::new_with_filter_set(set);
        let generic_keys = cosmetic::generic_keys(&joined);
        let generic_css = cosmetic::sheet(&blocker.hidden_class_id_selectors(
            &generic_keys.0,
            &generic_keys.1,
            &HashSet::new(),
        ));
        let phishing = phishing_rules
            .iter()
            .filter_map(|r| lists::phishing_host(r))
            .collect();
        Self {
            blocker,
            phishing,
            generic_css,
            generic_keys,
            page_rules: page_rules
                .iter()
                .map(|r| r.as_str())
                .collect::<Vec<_>>()
                .join("\n")
                .into(),
        }
    }

    /// The scriptlet rules, one per line, for the renderer's page engine.
    pub fn page_rules(&self) -> &Arc<str> {
        &self.page_rules
    }

    pub fn empty() -> Self {
        Self::build(&[], &[])
    }

    /// Whether the host of `url`, or a parent domain of it, is listed.
    pub fn is_phishing(&self, url: &url::Url) -> bool {
        let Some(host) = url.host_str() else {
            return false;
        };
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        let mut rest = host.as_str();
        loop {
            if self.phishing.contains(rest) {
                return true;
            }
            match rest.split_once('.') {
                Some((_, parent)) if parent.contains('.') => rest = parent,
                _ => return false,
            }
        }
    }

    pub fn engine(&self) -> &Engine {
        &self.blocker
    }

    pub(crate) fn generic_css(&self) -> &str {
        &self.generic_css
    }

    pub(crate) fn generic_keys(&self) -> (&[String], &[String]) {
        (&self.generic_keys.0, &self.generic_keys.1)
    }
}

/// One profile's blocker: the shared lists and its per-site switches.
pub struct Blocker {
    /// The lists, how many refreshes they carry (the first read at start
    /// never replaces a refresh that finished before it) and how many times
    /// they were replaced (renderers keep the newest rules).
    lists: RwLock<(Arc<Lists>, u64, u64)>,
    /// Registrable sites the person switched the shield off for, and how
    /// many times that set changed (renderers keep the newest).
    off: RwLock<(HashSet<String>, u64)>,
}

impl Blocker {
    pub fn new(lists: Arc<Lists>) -> Self {
        Self {
            lists: RwLock::new((lists, 0, 0)),
            off: RwLock::new((HashSet::new(), 0)),
        }
    }

    /// Refreshed lists, swapped whole.
    pub fn swap(&self, lists: Arc<Lists>) {
        if let Ok(mut slot) = self.lists.write() {
            *slot = (lists, slot.1 + 1, slot.2 + 1);
        }
    }

    /// The lists read from disk at start, unless a refresh came first.
    pub fn first_load(&self, lists: Arc<Lists>) {
        if let Ok(mut slot) = self.lists.write() {
            if slot.1 == 0 {
                slot.0 = lists;
                slot.2 += 1;
            }
        }
    }

    pub fn lists(&self) -> Option<Arc<Lists>> {
        self.lists.read().ok().map(|l| Arc::clone(&l.0))
    }

    /// The scriptlet rules for the renderers, and how many times the lists
    /// were replaced.
    pub fn page_rules(&self) -> (u64, Arc<str>) {
        self.lists.read().map_or_else(
            |_| (0, Arc::from("")),
            |l| (l.2, Arc::clone(l.0.page_rules())),
        )
    }

    /// Turns the shield off (or on) for the site of `page`.
    pub fn set_site_off(&self, page: &url::Url, off: bool) {
        let Some(key) = site::site_of(page) else {
            return;
        };
        if let Ok(mut set) = self.off.write() {
            let changed = if off {
                set.0.insert(key)
            } else {
                set.0.remove(&key)
            };
            if changed {
                set.1 += 1;
            }
        }
    }

    /// The registrable sites the shield is off for, and the set's
    /// generation.
    pub fn shield(&self) -> (u64, Vec<String>) {
        let Ok(set) = self.off.read() else {
            return (0, Vec::new());
        };
        let mut sites: Vec<String> = set.0.iter().cloned().collect();
        sites.sort_unstable();
        (set.1, sites)
    }

    pub fn site_off(&self, page: &url::Url) -> bool {
        let Some(key) = site::site_of(page) else {
            return false;
        };
        self.off.read().is_ok_and(|set| set.0.contains(&key))
    }

    /// Whether a request for `url` from the page `first_party` is blocked.
    pub fn blocks(&self, url: &str, first_party: &str, kind: Kind) -> bool {
        self.verdict(url, first_party, kind) == Verdict::Block
    }

    /// What happens to a request for `url` from the page `first_party`.
    /// A document is never blocked here (phishing is `is_phishing`'s), only
    /// stripped of parameters. A failure lets the request through.
    pub fn verdict(&self, url: &str, first_party: &str, kind: Kind) -> Verdict {
        let page = if kind == Kind::Document {
            url
        } else {
            first_party
        };
        if url::Url::parse(page).is_ok_and(|page| self.site_off(&page)) {
            return Verdict::Allow;
        }
        let Some(lists) = self.lists() else {
            return Verdict::Allow;
        };
        let Ok(request) = Request::new(url, page, kind.as_str(), "GET") else {
            return Verdict::Allow;
        };
        let result = lists.blocker.check_network_request(&request);
        if kind != Kind::Document && result.should_block() {
            return Verdict::Block;
        }
        match result.rewritten_url {
            Some(rewritten) if same_resource(url, &rewritten) => Verdict::Rewrite(rewritten),
            _ => Verdict::Allow,
        }
    }
}

/// A `removeparam` rewrite only drops query parameters: scheme, host and
/// path stay.
fn same_resource(url: &str, rewritten: &str) -> bool {
    match (url::Url::parse(url), url::Url::parse(rewritten)) {
        (Ok(a), Ok(b)) => {
            a.scheme() == b.scheme()
                && a.host() == b.host()
                && a.port() == b.port()
                && a.path() == b.path()
        }
        _ => false,
    }
}

/// The cached copy of each list, read and parsed (blocking: a worker).
/// A missing, oversized or unreadable list is skipped; the others load.
pub fn load_cached(dir: &std::path::Path) -> Lists {
    let mut blocker_rules = Vec::new();
    let mut phishing_rules = Vec::new();
    let mut total = 0usize;
    for source in lists::SOURCES {
        let path = dir.join(format!("{}.txt", source.id));
        let Ok(bytes) = read_capped(&path) else {
            continue;
        };
        let Ok(rules) = lists::prepare(&bytes, total) else {
            continue;
        };
        total += bytes.len();
        if source.phishing {
            phishing_rules.extend(rules.iter().cloned());
        }
        if source.blocker {
            blocker_rules.extend(rules);
        }
    }
    Lists::build(&blocker_rules, &phishing_rules)
}

fn read_capped(path: &std::path::Path) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(lists::MAX_LIST_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// The engine kind of a request in adblock's words.
pub fn kind_of(kind: berilo_engine::ResourceKind) -> Kind {
    use berilo_engine::ResourceKind as R;
    match kind {
        R::Document => Kind::Document,
        R::Subdocument => Kind::Subdocument,
        R::Stylesheet => Kind::Stylesheet,
        R::Script => Kind::Script,
        R::Image => Kind::Image,
        R::Font => Kind::Font,
        R::Media => Kind::Media,
        R::Xhr => Kind::Xhr,
        R::Ping => Kind::Ping,
        R::Other => Kind::Other,
    }
}

/// Connects the blocker to the engine: subresources, top-level
/// navigations and downloads are checked against it. The cached lists in
/// `dir` load on a thread of their own; until then nothing is blocked.
pub fn install(
    engine: &mut berilo_engine::cef::CefEngine,
    dir: std::path::PathBuf,
) -> Arc<Blocker> {
    let blocker = Arc::new(Blocker::new(Arc::new(Lists::empty())));
    let resources = Arc::clone(&blocker);
    let navigations = Arc::clone(&blocker);
    let downloads = Arc::clone(&blocker);
    engine.set_filters(
        Arc::new(move |q: &berilo_engine::ResourceQuery<'_>| {
            match resources.verdict(q.url, q.first_party, kind_of(q.kind)) {
                Verdict::Allow => berilo_engine::ResourceVerdict::Allow,
                Verdict::Block => berilo_engine::ResourceVerdict::Block,
                Verdict::Rewrite(url) => berilo_engine::ResourceVerdict::Rewrite(url),
            }
        }),
        Arc::new(move |url: &str| phishing(&navigations, url)),
    );
    engine.set_download_filter(Arc::new(move |url: &str| phishing(&downloads, url)));
    engine.set_page_source(Arc::new(page::Source(Arc::clone(&blocker))));
    let loading = Arc::clone(&blocker);
    let _ = std::thread::Builder::new()
        .name("berilo-lists".to_owned())
        .spawn(move || loading.first_load(Arc::new(load_cached(&dir))));
    blocker
}

fn phishing(blocker: &Blocker, url: &str) -> bool {
    let Ok(url) = url::Url::parse(url) else {
        return false;
    };
    blocker.lists().is_some_and(|lists| lists.is_phishing(&url))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(text: &str) -> Vec<String> {
        lists::prepare(text.as_bytes(), 0).unwrap_or_default()
    }

    #[test]
    fn start_load_never_replaces_a_refresh() {
        let blocker = Blocker::new(Arc::new(Lists::empty()));
        blocker.swap(Arc::new(Lists::build(&rules("||new.example^\n"), &[])));
        blocker.first_load(Arc::new(Lists::empty()));
        let page = "https://news.example.org/";
        assert!(
            blocker.blocks("https://new.example/x.js", page, Kind::Script),
            "the refresh stays"
        );
        let fresh = Blocker::new(Arc::new(Lists::empty()));
        fresh.first_load(Arc::new(Lists::build(&rules("||old.example^\n"), &[])));
        assert!(fresh.blocks("https://old.example/x.js", page, Kind::Script));
    }

    #[test]
    fn request_blocked_by_rule() {
        let lists = Arc::new(Lists::build(
            &rules("||ads.example^\n@@||ads.example/ok.js\n"),
            &[],
        ));
        let blocker = Blocker::new(lists);
        let page = "https://news.example.org/";
        assert!(blocker.blocks("https://ads.example/x.js", page, Kind::Script));
        assert!(!blocker.blocks("https://ads.example/ok.js", page, Kind::Script));
        assert!(!blocker.blocks("https://cdn.example.org/x.js", page, Kind::Script));
        assert!(
            !blocker.blocks("https://ads.example/", page, Kind::Document),
            "navigations are phishing's"
        );
    }

    #[test]
    fn site_toggle_disables_blocking() -> Result<(), Box<dyn std::error::Error>> {
        let blocker = Blocker::new(Arc::new(Lists::build(&rules("||ads.example^\n"), &[])));
        let page = url::Url::parse("https://shop.example.org/cart")?;
        blocker.set_site_off(&page, true);
        assert!(!blocker.blocks("https://ads.example/x.js", page.as_str(), Kind::Script));
        assert!(blocker.blocks(
            "https://ads.example/x.js",
            "https://other.example/",
            Kind::Script
        ));
        blocker.set_site_off(&page, false);
        assert!(blocker.blocks("https://ads.example/x.js", page.as_str(), Kind::Script));
        Ok(())
    }

    #[test]
    fn phishing_domain_blocks_navigation() -> Result<(), Box<dyn std::error::Error>> {
        let lists = Lists::build(
            &rules("@@||evil.example^$document\n"),
            &rules("||evil.example^\n@@||evil.example^\n||bad.example$badfilter\n"),
        );
        let url = |u: &str| url::Url::parse(u);
        assert!(lists.is_phishing(&url("https://evil.example/login")?));
        assert!(
            lists.is_phishing(&url("https://www.evil.example/")?),
            "subdomains too"
        );
        assert!(!lists.is_phishing(&url("https://notevil.example/")?));
        assert!(
            !lists.is_phishing(&url("https://bad.example/")?),
            "badfilter never makes a host"
        );
        Ok(())
    }

    #[test]
    fn engines_cross_threads() {
        fn shared<T: Send + Sync>() {}
        shared::<Blocker>();
        shared::<Lists>();
    }

    #[test]
    fn cached_lists_load_and_bad_ones_are_skipped() -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("berilo-lists-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join("easylist.txt"), "||ads.example^\n")?;
        std::fs::write(dir.join("phishing-filter.txt"), "||evil.example^\n")?;
        std::fs::write(dir.join("easyprivacy.txt"), [0xffu8, 0xfe])?;
        let lists = load_cached(&dir);
        let blocker = Blocker::new(Arc::new(lists));
        assert!(blocker.blocks(
            "https://ads.example/a.js",
            "https://x.example/",
            Kind::Script
        ));
        let phishing = blocker.lists().ok_or("value missing")?;
        assert!(phishing.is_phishing(&url::Url::parse("https://evil.example/")?));
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn swap_replaces_the_lists_whole() {
        let blocker = Blocker::new(Arc::new(Lists::empty()));
        assert!(!blocker.blocks(
            "https://ads.example/x.js",
            "https://a.example/",
            Kind::Script
        ));
        blocker.swap(Arc::new(Lists::build(&rules("||ads.example^\n"), &[])));
        assert!(blocker.blocks(
            "https://ads.example/x.js",
            "https://a.example/",
            Kind::Script
        ));
    }
}
