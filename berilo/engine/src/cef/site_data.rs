//! Cookies, cache and site storage: which hosts keep cookies, clearing one site, and clearing a whole profile when Berilo exits (threat model 11).

use std::{
    os::raw::c_int,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

use cef::*;

use super::{browser_settings, cdp, client, state, window_info, CefEngine};
use crate::{
    consent,
    policy::Policy,
    seam::{CdpCall, DataSession, EngineEvent},
};

/// Longest wait for a clearing or a listing.
pub(super) const WITHIN: Duration = Duration::from_secs(3);

/// Runs CEF's work until `done` or the deadline; whether it was done.
fn run_until(deadline: Instant, done: impl Fn() -> bool) -> bool {
    loop {
        if done() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        do_message_loop_work();
        std::thread::sleep(Duration::from_millis(2));
    }
}

wrap_completion_callback! {
    struct Flushed {
        done: Arc<AtomicUsize>,
    }

    impl CompletionCallback {
        fn on_complete(&self) {
            self.done.fetch_add(1, Ordering::SeqCst);
        }
    }
}

wrap_delete_cookies_callback! {
    struct Deleted {
        manager: CookieManager,
        done: Arc<AtomicUsize>,
    }

    impl DeleteCookiesCallback {
        /// Deleted in memory: done only once it is on disk.
        fn on_complete(&self, _num_deleted: c_int) {
            let mut flushed = Flushed::new(Arc::clone(&self.done));
            self.manager.flush_store(Some(&mut flushed));
        }
    }
}

type Seen = Arc<Mutex<Vec<String>>>;

wrap_cookie_visitor! {
    struct Visit {
        // Each cookie's domain.
        seen: Seen,
        // Cookies of these hosts are deleted as they are seen.
        delete: Arc<Vec<String>>,
    }

    impl CookieVisitor {
        fn visit(
            &self,
            cookie: Option<&Cookie>,
            _count: c_int,
            _total: c_int,
            delete_cookie: Option<&mut c_int>,
        ) -> c_int {
            let Some(cookie) = cookie else { return 1 };
            let domain = cookie.domain.to_string();
            if self.delete.iter().any(|host| host == domain.trim_start_matches('.')) {
                if let Some(delete) = delete_cookie {
                    *delete = 1;
                }
            }
            if let Ok(mut seen) = self.seen.lock() {
                seen.push(domain);
            }
            1
        }
    }
}

/// Walks every cookie of `manager`, deleting those of `delete`; the domains
/// seen. CEF releases the visitor once it is through.
fn visit(manager: &CookieManager, delete: &[String], deadline: Instant) -> Option<Vec<String>> {
    let seen: Seen = Arc::default();
    let mut visitor = Visit::new(Arc::clone(&seen), Arc::new(delete.to_vec()));
    let started = manager.visit_all_cookies(Some(&mut visitor)) == 1;
    drop(visitor);
    (started && run_until(deadline, || Arc::strong_count(&seen) == 1))
        .then(|| seen.lock().map(|s| s.clone()).unwrap_or_default())
}

/// The consent cookies of one read. It answers as it is dropped: CEF lets go
/// of the visitor after the last cookie, and without a call when there is none.
struct Consent {
    browser: i32,
    id: u32,
    cookies: Mutex<Vec<(String, String)>>,
    /// The walk began, and did not stop at the cap.
    whole: AtomicBool,
}

impl Drop for Consent {
    fn drop(&mut self) {
        let stored = match self.cookies.get_mut() {
            Ok(cookies) if *self.whole.get_mut() => {
                consent::read(cookies.iter().map(|(n, v)| (n.as_str(), v.as_str())))
            }
            _ => consent::Stored::Unclear,
        };
        let (browser, id) = (self.browser, self.id);
        state::post_ui(move || {
            state::emit(browser, |view| EngineEvent::Consent { view, id, stored });
        });
    }
}

wrap_cookie_visitor! {
    struct VisitConsent {
        read: Arc<Consent>,
    }

    impl CookieVisitor {
        fn visit(
            &self,
            cookie: Option<&Cookie>,
            count: c_int,
            _total: c_int,
            _delete_cookie: Option<&mut c_int>,
        ) -> c_int {
            if usize::try_from(count).map_or(true, |seen| seen >= consent::COOKIES_MAX) {
                self.read.whole.store(false, Ordering::SeqCst);
                return 0;
            }
            let Some(cookie) = cookie else { return 1 };
            let name = cookie.name.to_string();
            if consent::is_known(&name) {
                if let Ok(mut cookies) = self.read.cookies.lock() {
                    cookies.push((name, cookie.value.to_string()));
                }
            }
            1
        }
    }
}

/// Reads the cookies the top page's own address gets, `HttpOnly` included, and
/// says only what those of the known consent platforms mean.
pub(super) fn read_consent(browser: &Browser, browser_id: i32, id: u32) {
    let read = Arc::new(Consent {
        browser: browser_id,
        id,
        cookies: Mutex::default(),
        whole: AtomicBool::new(false),
    });
    let manager = browser
        .host()
        .and_then(|host| host.request_context())
        .and_then(|context| context.cookie_manager(None));
    let url = browser
        .main_frame()
        .map(|f| CefString::from(&f.url()).to_string());
    if let (Some(manager), Some(url)) = (manager, url.filter(|url| url.starts_with("http"))) {
        // Before the call: the visitor may say it is not.
        read.whole.store(true, Ordering::SeqCst);
        let mut visitor = VisitConsent::new(Arc::clone(&read));
        let url = url.as_str().into();
        if manager.visit_url_cookies(Some(&url), 1, Some(&mut visitor)) != 1 {
            read.whole.store(false, Ordering::SeqCst);
        }
    }
}

/// Starts deleting every cookie and the HTTP cache; `done` counts two.
fn start_clearing(context: &RequestContext, done: &Arc<AtomicUsize>) -> bool {
    let Some(manager) = context.cookie_manager(None) else {
        return false;
    };
    let mut deleted = Deleted::new(manager.clone(), Arc::clone(done));
    let mut cache = Flushed::new(Arc::clone(done));
    context.clear_http_cache(Some(&mut cache));
    manager.delete_cookies(None, None, Some(&mut deleted)) == 1
}

/// Deletes the cookies and the cache of each context, all within [`WITHIN`];
/// which of them finished.
pub(super) fn clear_all(contexts: &[&RequestContext]) -> Vec<bool> {
    let started: Vec<(Arc<AtomicUsize>, bool)> = contexts
        .iter()
        .map(|context| {
            let done = Arc::default();
            let ok = start_clearing(context, &done);
            (done, ok)
        })
        .collect();
    let deadline = Instant::now() + WITHIN;
    started
        .iter()
        .map(|(done, ok)| *ok && run_until(deadline, || done.load(Ordering::SeqCst) >= 2))
        .collect()
}

wrap_dev_tools_message_observer! {
    struct Answered {
        ok: Arc<AtomicUsize>,
        all: Arc<AtomicUsize>,
    }

    impl DevToolsMessageObserver {
        fn on_dev_tools_method_result(
            &self,
            _browser: Option<&mut Browser>,
            _message_id: c_int,
            success: c_int,
            _result: Option<&[u8]>,
        ) {
            self.ok.fetch_add(usize::from(success != 0), Ordering::SeqCst);
            self.all.fetch_add(1, Ordering::SeqCst);
        }
    }
}

impl CefEngine {
    /// If the setting asks, deletes the cookies and cache of every profile
    /// opened in this run; one not finished stays owed to the next start.
    pub(super) fn clear_for_exit(&mut self) {
        if !self.policy.clear_on_exit {
            return;
        }
        let open: Vec<_> = self.sessions.iter().filter(|(d, _)| d.is_dir()).collect();
        let contexts: Vec<_> = open.iter().map(|(_, context)| context).collect();
        for ((dir, _), done) in open.iter().zip(clear_all(&contexts)) {
            crate::leftover::set(dir, !done);
        }
    }

    /// What an exit does, for the harness (one CEF per process).
    #[cfg(feature = "harness")]
    pub fn exit_clearing_for_harness(&mut self) {
        self.clear_for_exit();
    }

    /// The domain of each cookie the profile keeps, with how many: nothing
    /// of their names or values leaves the engine.
    pub(super) fn cookie_domains_of(
        &mut self,
        session: &DataSession,
    ) -> Option<Vec<(String, u32)>> {
        let manager = self.context(session)?.cookie_manager(None)?;
        let seen = visit(&manager, &[], Instant::now() + WITHIN)?;
        let mut counts = std::collections::BTreeMap::new();
        for domain in seen {
            *counts.entry(domain).or_insert(0u32) += 1;
        }
        Some(counts.into_iter().collect())
    }

    /// Deletes the cookies of `hosts` and the storage of `origins` in the
    /// profile, nothing else; whether all of it was done in time.
    pub(super) fn clear_site_of(
        &mut self,
        session: &DataSession,
        hosts: &[String],
        origins: &[String],
    ) -> bool {
        let Some(mut context) = self.context(session) else {
            return false;
        };
        let deadline = Instant::now() + WITHIN;
        let Some(manager) = context.cookie_manager(None) else {
            return false;
        };
        let visited = visit(&manager, hosts, deadline).is_some();
        let flushed: Arc<AtomicUsize> = Arc::default();
        let mut callback = Flushed::new(Arc::clone(&flushed));
        manager.flush_store(Some(&mut callback));
        let cookies = visited && run_until(deadline, || flushed.load(Ordering::SeqCst) == 1);
        self.clear_storage(&mut context, origins, deadline) && cookies
    }

    /// Storage is cleared through DevTools, which needs a page of the
    /// profile: a hidden blank one, closed once every call answered.
    fn clear_storage(
        &mut self,
        context: &mut RequestContext,
        origins: &[String],
        deadline: Instant,
    ) -> bool {
        if origins.is_empty() {
            return true;
        }
        let blank = browser_host_create_browser_sync(
            Some(&window_info(self.cpu_frames)),
            Some(&mut client::new_client(0)),
            Some(&"about:blank".into()),
            Some(&browser_settings(Policy::default().frame_rate)),
            None,
            Some(context),
        );
        let Some(host) = blank.and_then(|browser| browser.host()) else {
            return false;
        };
        host.was_hidden(1);
        let (ok, all): (Arc<AtomicUsize>, Arc<AtomicUsize>) = Default::default();
        let observer = host.add_dev_tools_message_observer(Some(&mut Answered::new(
            Arc::clone(&ok),
            Arc::clone(&all),
        )));
        let mut sent = 0;
        for origin in origins {
            let (method, params) = cdp::method(&CdpCall::ClearOrigin {
                origin: origin.clone(),
            });
            let mut dict =
                cef::parse_json(Some(&params.as_str().into()), JsonParserOptions::default())
                    .and_then(|v| v.dictionary());
            sent += usize::from(
                host.execute_dev_tools_method(0, Some(&method.into()), dict.as_mut()) != 0,
            );
        }
        let answered = run_until(deadline, || all.load(Ordering::SeqCst) >= sent);
        drop(observer);
        host.close_browser(1);
        answered && ok.load(Ordering::SeqCst) == origins.len()
    }
}
