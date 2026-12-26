//! Berilo's request filters as the engine runs them (threat model 5.7):
//! the blocker on every subresource (CEF's IO thread) and the phishing
//! check on every top-level navigation, with the per-tab pass a person
//! gives behind "Detalles".

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, OnceLock},
};

use cef::*;

use berilo_core::site::{is_local_host, is_loopback_host};

use crate::policy::{HttpPolicy, PhishingPolicy};
use crate::seam::{ResourceKind, ResourceQuery, ResourceVerdict, ViewId};

/// What happens to a request. Called on CEF's IO thread.
pub type ResourceFilter = Arc<dyn Fn(&ResourceQuery<'_>) -> ResourceVerdict + Send + Sync>;
/// Whether a top-level navigation to this URL is on the phishing list.
pub type NavigationFilter = Arc<dyn Fn(&str) -> bool + Send + Sync>;

static RESOURCES: OnceLock<ResourceFilter> = OnceLock::new();
static NAVIGATIONS: OnceLock<NavigationFilter> = OnceLock::new();
/// Browser id to view, readable from the IO thread (the shared state is the
/// UI thread's).
static VIEW_OF: OnceLock<Mutex<HashMap<i32, ViewId>>> = OnceLock::new();

pub fn set_resource_filter(filter: ResourceFilter) {
    let _ = RESOURCES.set(filter);
}

pub fn set_navigation_filter(filter: NavigationFilter) {
    let _ = NAVIGATIONS.set(filter);
}

fn views() -> &'static Mutex<HashMap<i32, ViewId>> {
    VIEW_OF.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn register(browser: i32, view: ViewId) {
    if let Ok(mut map) = views().lock() {
        map.insert(browser, view);
    }
}

pub fn forget(browser: i32) {
    if let Ok(mut map) = views().lock() {
        map.remove(&browser);
    }
}

fn kind(resource: ResourceType) -> ResourceKind {
    match resource {
        t if t == ResourceType::MAIN_FRAME => ResourceKind::Document,
        t if t == ResourceType::SUB_FRAME => ResourceKind::Subdocument,
        t if t == ResourceType::STYLESHEET => ResourceKind::Stylesheet,
        t if t == ResourceType::SCRIPT
            || t == ResourceType::WORKER
            || t == ResourceType::SHARED_WORKER =>
        {
            ResourceKind::Script
        }
        t if t == ResourceType::IMAGE || t == ResourceType::FAVICON => ResourceKind::Image,
        t if t == ResourceType::FONT_RESOURCE => ResourceKind::Font,
        t if t == ResourceType::MEDIA => ResourceKind::Media,
        t if t == ResourceType::XHR => ResourceKind::Xhr,
        t if t == ResourceType::PING || t == ResourceType::CSP_REPORT => ResourceKind::Ping,
        _ => ResourceKind::Other,
    }
}

/// What the blocker does with this request (IO thread).
pub fn verdict(
    browser: i32,
    frame: Option<&mut Frame>,
    request: &mut cef::Request,
) -> ResourceVerdict {
    let Some(filter) = RESOURCES.get() else {
        return ResourceVerdict::Allow;
    };
    let url = CefString::from(&request.url()).to_string();
    // The page the request is made for: the top frame's committed URL, else
    // the frame's own.
    let first_party = frame
        .map(|f| {
            let top = f
                .browser()
                .and_then(|b| b.main_frame())
                .map(|m| CefString::from(&m.url()).to_string());
            top.unwrap_or_else(|| CefString::from(&f.url()).to_string())
        })
        .unwrap_or_default();
    let view = views()
        .lock()
        .ok()
        .and_then(|map| map.get(&browser).copied());
    filter(&ResourceQuery {
        view,
        url: &url,
        first_party: &first_party,
        kind: kind(request.resource_type()),
    })
}

/// The rule for a listed host. A frame has no sheet: anything but `Go`
/// cancels it, and with the setting off it goes on only inside its own site.
fn phishing_rule(policy: PhishingPolicy, passed: bool, frame_elsewhere: bool) -> Verdict {
    match policy {
        PhishingPolicy::Block => Verdict::Refuse,
        PhishingPolicy::Warn if passed => Verdict::Go,
        PhishingPolicy::Off if !frame_elsewhere => Verdict::Go,
        PhishingPolicy::Warn | PhishingPolicy::Off => Verdict::Ask,
    }
}

/// What a navigation to `url` meets for being listed; `top` is the top
/// frame's address when a frame navigates (UI thread).
pub fn phishing(browser: i32, url: &str, top: Option<&str>) -> Verdict {
    if !NAVIGATIONS.get().is_some_and(|listed| listed(url)) {
        return Verdict::Go;
    }
    let host = host_of(url);
    let elsewhere = top.is_some_and(|top| host_of(top) != host);
    super::state::with(|s| {
        let passed = s
            .phishing_passed
            .get(&browser)
            .is_some_and(|hosts| hosts.contains(&host));
        phishing_rule(s.policy.phishing, passed, elsewhere)
    })
    .unwrap_or(Verdict::Refuse)
}

/// What a navigation meets before it starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Go,
    Ask,
    Refuse,
}

/// The rule for unencrypted pages (5.2 rule 8), `passed` aside.
fn http_rule(policy: HttpPolicy, url: &str) -> Verdict {
    let Ok(url) = url::Url::parse(url) else {
        return Verdict::Go;
    };
    let (true, Some(host)) = (url.scheme() == "http", url.host()) else {
        return Verdict::Go;
    };
    match policy {
        HttpPolicy::Allow => Verdict::Go,
        HttpPolicy::Ask if is_local_host(&host) => Verdict::Go,
        HttpPolicy::Ask => Verdict::Ask,
        HttpPolicy::Never if is_loopback_host(&host) => Verdict::Go,
        HttpPolicy::Never => Verdict::Refuse,
    }
}

/// Whether the top frame of `browser` may go to `url` unencrypted (UI
/// thread).
pub fn http(browser: i32, url: &str) -> Verdict {
    super::state::with(|s| {
        let verdict = http_rule(s.policy.http, url);
        let passed = || {
            let host = host_of(url);
            s.http_passed
                .get(&browser)
                .is_some_and(|hosts| hosts.contains(&host))
        };
        if verdict == Verdict::Ask && passed() {
            return Verdict::Go;
        }
        verdict
    })
    .unwrap_or(Verdict::Refuse)
}

pub fn host_of(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_owned))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_listed_host_follows_the_setting() {
        use PhishingPolicy::{Block, Off, Warn};
        use Verdict::{Ask, Go, Refuse};
        for (policy, passed, frame_elsewhere, want) in [
            (Warn, false, false, Ask),
            (Warn, true, false, Go),
            (Block, false, false, Refuse),
            (Block, true, false, Refuse),
            (Off, false, false, Go),
            (Off, true, true, Ask),
        ] {
            let verdict = phishing_rule(policy, passed, frame_elsewhere);
            assert_eq!(verdict, want, "{policy:?} {passed} {frame_elsewhere}");
        }
    }

    #[test]
    fn only_public_http_pages_are_stopped() {
        use Verdict::{Ask, Go, Refuse};
        for (url, ask, never) in [
            ("http://example.com/", Ask, Refuse),
            ("https://example.com/", Go, Go),
            ("http://192.168.1.1/", Go, Refuse),
            ("http://nas.lan/", Go, Refuse),
            ("http://localhost:8080/", Go, Go),
            ("http://127.0.0.1/", Go, Go),
            ("about:blank", Go, Go),
        ] {
            assert_eq!(http_rule(HttpPolicy::Ask, url), ask, "{url}");
            assert_eq!(http_rule(HttpPolicy::Never, url), never, "{url}");
            assert_eq!(http_rule(HttpPolicy::Allow, url), Go, "{url}");
        }
    }
}
