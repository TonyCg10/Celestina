//! Berilo's request filters as the engine runs them (threat model 5.7):
//! the blocker on every subresource (CEF's IO thread) and the phishing
//! check on every top-level navigation, with the per-tab pass a person
//! gives behind "Detalles".

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, OnceLock},
};

use cef::*;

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

/// Whether a top-level navigation to `url` is listed and not passed for
/// this tab (UI thread).
pub fn is_phishing(browser: i32, url: &str) -> bool {
    let Some(filter) = NAVIGATIONS.get() else {
        return false;
    };
    if !filter(url) {
        return false;
    }
    let host = host_of(url);
    !super::state::with(|s| {
        s.phishing_passed
            .get(&browser)
            .is_some_and(|hosts| hosts.contains(&host))
    })
    .unwrap_or(false)
}

pub fn host_of(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_owned))
        .unwrap_or_default()
}
