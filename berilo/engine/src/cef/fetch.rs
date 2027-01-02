//! Data fetches outside any page (threat model 5.7: filter lists): one GET
//! with no cookies, no cache and no credentials, a byte cap and a deadline,
//! answered as `EngineEvent::Fetched`. Runs on CEF's UI thread.
//!
//! A site icon of the vault ([`icon`]) is such a GET that only follows
//! redirects of its own origin; its bytes are decoded by a view's renderer
//! and answered as `EngineEvent::Icon`.
//!
//! A picture of the image zoom ([`picture`]) is one whose address a page
//! chose: every hop must be one Berilo may fetch, and its bytes go to
//! [`samples`].
//!
//! A translation model ([`model`]) only comes from the catalogue's host and
//! ends at its catalogued size (threat model 6.14).

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use cef::*;

use super::{samples, state};
use crate::seam::{EngineEvent, FetchError, FetchId};

/// What a fetch is for, which says where it may go and who takes its bytes.
#[derive(Clone)]
enum Purpose {
    Data,
    /// Data that only its own origin may answer.
    Pinned,
    /// A site icon, and the view's browser that decodes it.
    Icon(BrowserHost),
    /// The sample of this number.
    Picture(u32),
    /// A translation model. Its deadline moves with each byte, up to
    /// `until`; `told` is the last progress reported.
    Model {
        until: Instant,
        told: usize,
    },
}

impl Purpose {
    /// Whether the fetch may go to `url`, its first address.
    fn may_start(&self, url: &str) -> bool {
        match self {
            Self::Data | Self::Pinned | Self::Icon(_) => allowed(url),
            Self::Picture(_) => picture_allowed(url),
            Self::Model { .. } => berilo_translate::may_fetch(url),
        }
    }

    /// Whether a redirect of `from` may take it to `next`.
    fn may_follow(&self, from: &str, next: &str) -> bool {
        let own = !matches!(self, Self::Pinned | Self::Icon(_)) || same_origin(from, next);
        own && self.may_start(next)
    }
}

/// A fetch in flight: its bytes so far and how to stop it.
pub struct Fetch {
    url: String,
    hops: u8,
    bytes: Vec<u8>,
    max: usize,
    deadline: Instant,
    too_large: bool,
    request: Option<Urlrequest>,
    purpose: Purpose,
}

impl Fetch {
    /// A model got more bytes: it has longer to go on, and its progress comes
    /// back when it is time to report it.
    fn advanced(&mut self, now: Instant) -> Option<u64> {
        let Purpose::Model { until, told } = &mut self.purpose else {
            return None;
        };
        self.deadline = (now + MODEL_STALL).min(*until);
        let received = self.bytes.len();
        if received.saturating_sub(*told) < MODEL_STEP {
            return None;
        }
        *told = received;
        Some(received as u64)
    }

    /// The fetch again from nothing, at the address a redirect named.
    fn hop(mut self, next: String) -> Self {
        if let Purpose::Model { told, .. } = &mut self.purpose {
            *told = 0;
        }
        Self {
            url: next,
            hops: self.hops + 1,
            bytes: Vec::new(),
            request: None,
            ..self
        }
    }
}

#[derive(Default)]
pub struct Fetches {
    next: u32,
    live: HashMap<u32, Fetch>,
}

/// Redirects a fetch follows, each hop checked by [`allowed`].
const MAX_HOPS: u8 = 5;

/// Most bytes of a site icon, and how long it may take.
const ICON_MAX_BYTES: usize = 64 * 1024;
const ICON_TIMEOUT: Duration = Duration::from_secs(10);

/// How long a model's fetch may go without a byte, and how long it may take.
const MODEL_STALL: Duration = Duration::from_secs(30);
const MODEL_TIMEOUT: Duration = Duration::from_secs(60 * 60);
/// Bytes of a model between two reports of its progress.
const MODEL_STEP: usize = 256 * 1024;

/// Whether a fetch may go to (or be redirected to) `url`: https only; the
/// harness also serves plain http on the loopback address.
fn allowed(url: &str) -> bool {
    let Ok(url) = url::Url::parse(url) else {
        return false;
    };
    match url.scheme() {
        "https" => true,
        #[cfg(any(test, feature = "harness"))]
        "http" => matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]")),
        _ => false,
    }
}

/// Whether a picture's fetch may go to `url`: [`allowed`], and by `https`
/// only where the zoom's own rule lets Berilo go.
fn picture_allowed(url: &str) -> bool {
    let secure = url::Url::parse(url).is_ok_and(|url| url.scheme() == "https");
    allowed(url) && (!secure || berilo_zoom::fetchable(url))
}

/// Starts a GET of `url`; the answer comes as `EngineEvent::Fetched`.
pub fn start(url: &str, max: usize, timeout: Duration) -> FetchId {
    begin(url, max, timeout, Purpose::Data)
}

/// Like [`start`], but a redirect off the address's origin is refused.
pub fn pinned(url: &str, max: usize, timeout: Duration) -> FetchId {
    begin(url, max, timeout, Purpose::Pinned)
}

/// Starts a GET of the site icon at `url`, decoded by `decoder`'s renderer
/// (4.4); the answer comes as `EngineEvent::Icon`. Without a decoder
/// nothing is asked.
pub fn icon(url: &str, decoder: Option<BrowserHost>) -> FetchId {
    match decoder {
        Some(host) => begin(url, ICON_MAX_BYTES, ICON_TIMEOUT, Purpose::Icon(host)),
        None => {
            let id = next_id();
            state::with(|s| s.events.push(no_icon(id)));
            FetchId(id)
        }
    }
}

/// Starts a GET of a file of the translation catalogue; the answer comes as
/// `EngineEvent::Fetched`, its progress before it.
pub fn model(file: &berilo_translate::File) -> FetchId {
    let max = usize::try_from(file.size()).unwrap_or(0);
    let until = Instant::now() + MODEL_TIMEOUT;
    let purpose = Purpose::Model { until, told: 0 };
    begin(&file.url(), max, MODEL_STALL, purpose)
}

/// Stops fetch `id`, which then answers nothing.
pub fn stop(id: FetchId) {
    let fetch = state::with(|s| s.fetches.live.remove(&id.0)).flatten();
    if let Some(request) = fetch.and_then(|f| f.request) {
        request.cancel();
    }
}

/// Starts a GET of the picture of sample `sample`; the answer goes to
/// [`samples::fetched`].
pub(super) fn picture(sample: u32, url: &str, max: usize, timeout: Duration) {
    begin(url, max, timeout, Purpose::Picture(sample));
}

/// Stops the fetch of sample `sample`, which then answers nothing.
pub(super) fn stop_picture(sample: u32) {
    let request = state::with(|s| {
        let live = &mut s.fetches.live;
        let mut ids = live.iter();
        let (id, _) = ids.find(|(_, f)| matches!(f.purpose, Purpose::Picture(n) if n == sample))?;
        let id = *id;
        live.remove(&id)?.request
    });
    if let Some(request) = request.flatten() {
        request.cancel();
    }
}

fn next_id() -> u32 {
    state::with(|s| {
        s.fetches.next = s.fetches.next.wrapping_add(1);
        s.fetches.next
    })
    .unwrap_or(0)
}

fn begin(url: &str, max: usize, timeout: Duration, purpose: Purpose) -> FetchId {
    let id = next_id();
    let fetch_id = FetchId(id);
    if !purpose.may_start(url) {
        answer(id, purpose, Err(FetchError::NotHttps));
        return fetch_id;
    }
    state::with(|s| {
        s.fetches.live.insert(
            id,
            Fetch {
                url: url.to_owned(),
                hops: 0,
                bytes: Vec::new(),
                max,
                deadline: Instant::now() + timeout,
                too_large: false,
                request: None,
                purpose,
            },
        )
    });
    send(id, url);
    fetch_id
}

/// Sends one hop of fetch `id`. Redirects stop the request: the next hop is
/// checked and sent here again ([`follow`]).
fn send(id: u32, url: &str) {
    let Some(request) = request_create() else {
        finish(id, Err(FetchError::Failed));
        return;
    };
    request.set_url(Some(&url.into()));
    request.set_method(Some(&"GET".into()));
    request.set_flags(
        (sys::cef_urlrequest_flags_t::UR_FLAG_DISABLE_CACHE.0
            | sys::cef_urlrequest_flags_t::UR_FLAG_STOP_ON_REDIRECT.0) as _,
    );
    let picture = state::with(|s| {
        let fetch = s.fetches.live.get(&id)?;
        matches!(fetch.purpose, Purpose::Picture(_)).then_some(())
    });
    if picture.flatten().is_some() {
        // The kinds whose size is read before they are decoded.
        let kinds = "image/webp,image/png,image/jpeg,image/gif;q=0.9,*/*;q=0.1";
        request.set_header_by_name(Some(&"Accept".into()), Some(&kinds.into()), 1);
    }
    let mut client = Fetcher::new(id);
    let mut request = request;
    match urlrequest_create(Some(&mut request), Some(&mut client), None) {
        Some(live) => {
            state::with(|s| {
                if let Some(fetch) = s.fetches.live.get_mut(&id) {
                    fetch.request = Some(live);
                }
            });
        }
        None => finish(id, Err(FetchError::Failed)),
    }
}

/// Stops fetches past their deadline.
pub fn expire(now: Instant) {
    let overdue: Vec<u32> = state::with(|s| {
        s.fetches
            .live
            .iter()
            .filter(|(_, f)| f.deadline <= now)
            .map(|(id, _)| *id)
            .collect()
    })
    .unwrap_or_default();
    for id in overdue {
        let request =
            state::with(|s| s.fetches.live.get_mut(&id).and_then(|f| f.request.take())).flatten();
        finish(id, Err(FetchError::TimedOut));
        if let Some(request) = request {
            request.cancel();
        }
    }
}

/// Reports the fetch; `on_request_complete` then finds nothing to report.
fn finish(id: u32, result: Result<Vec<u8>, FetchError>) {
    if let Some(fetch) = state::with(|s| s.fetches.live.remove(&id)).flatten() {
        answer(id, fetch.purpose, result);
    }
}

fn no_icon(id: u32) -> EngineEvent {
    EngineEvent::Icon {
        id: FetchId(id),
        picture: None,
    }
}

/// The event a finished fetch gives, or its next step: an icon's decode, a
/// picture's sample.
fn answer(id: u32, purpose: Purpose, result: Result<Vec<u8>, FetchError>) {
    let event = match (purpose, result) {
        (Purpose::Picture(sample), result) => return samples::fetched(sample, result),
        (Purpose::Data | Purpose::Pinned | Purpose::Model { .. }, result) => EngineEvent::Fetched {
            id: FetchId(id),
            result,
        },
        (Purpose::Icon(host), Ok(bytes)) if !bytes.is_empty() => {
            return super::client::decode_icon(&host, FetchId(id), &bytes);
        }
        (Purpose::Icon(_), _) => no_icon(id),
    };
    state::with(|s| s.events.push(event));
}

wrap_urlrequest_client! {
    pub struct Fetcher {
        id: u32,
    }

    impl UrlrequestClient {
        fn on_download_data(&self, request: Option<&mut Urlrequest>, data: *const u8, data_length: usize) {
            if data.is_null() || data_length == 0 {
                return;
            }
            // SAFETY: CEF passes `data_length` readable bytes at `data`, valid
            // for the duration of this call; they are copied before it ends.
            let chunk = unsafe { std::slice::from_raw_parts(data, data_length) };
            let over = state::with(|s| {
                let fetch = s.fetches.live.get_mut(&self.id)?;
                if fetch.bytes.len().saturating_add(chunk.len()) > fetch.max {
                    fetch.too_large = true;
                    return Some(true);
                }
                fetch.bytes.extend_from_slice(chunk);
                if let Some(received) = fetch.advanced(Instant::now()) {
                    let id = FetchId(self.id);
                    s.events.push(EngineEvent::FetchProgress { id, received });
                }
                Some(false)
            })
            .flatten()
            .unwrap_or(false);
            if over {
                if let Some(request) = request {
                    request.cancel();
                }
            }
        }

        fn on_request_complete(&self, request: Option<&mut Urlrequest>) {
            let Some(fetch) = state::with(|s| s.fetches.live.remove(&self.id)).flatten() else {
                return;
            };
            let fetch = match follow(fetch, request.as_deref()) {
                Ok(next) => {
                    let url = next.url.clone();
                    state::with(|s| s.fetches.live.insert(self.id, next));
                    send(self.id, &url);
                    return;
                }
                Err(fetch) => fetch,
            };
            let purpose = fetch.purpose.clone();
            let result = outcome(fetch, request.as_deref());
            answer(self.id, purpose, result);
        }

        fn auth_credentials(
            &self,
            _is_proxy: ::std::os::raw::c_int,
            _host: Option<&CefString>,
            _port: ::std::os::raw::c_int,
            _realm: Option<&CefString>,
            _scheme: Option<&CefString>,
            _callback: Option<&mut AuthCallback>,
        ) -> ::std::os::raw::c_int {
            0
        }
    }
}

/// The next hop when the answer is a redirect to an allowed address within
/// `MAX_HOPS`; otherwise the fetch back, for [`outcome`].
fn follow(fetch: Fetch, request: Option<&Urlrequest>) -> Result<Fetch, Fetch> {
    let Some(response) = request.and_then(|r| r.response()) else {
        return Err(fetch);
    };
    if !(300..400).contains(&response.status()) {
        return Err(fetch);
    }
    let location = CefString::from(&response.header_by_name(Some(&"Location".into()))).to_string();
    let next = url::Url::parse(&fetch.url)
        .and_then(|base| base.join(&location))
        .map(String::from);
    match next {
        Ok(next)
            if fetch.hops < MAX_HOPS
                && !fetch.too_large
                && fetch.purpose.may_follow(&fetch.url, &next) =>
        {
            Ok(fetch.hop(next))
        }
        _ => Err(fetch),
    }
}

fn same_origin(a: &str, b: &str) -> bool {
    let origin = |u: &str| url::Url::parse(u).ok().map(|u| u.origin());
    origin(a).is_some_and(|a| Some(a) == origin(b))
}

fn outcome(fetch: Fetch, request: Option<&Urlrequest>) -> Result<Vec<u8>, FetchError> {
    if fetch.too_large {
        return Err(FetchError::TooLarge);
    }
    let Some(request) = request else {
        return Err(FetchError::Failed);
    };
    let Some(response) = request.response() else {
        return Err(FetchError::Failed);
    };
    // A redirect not followed: to a refused address, or one hop too many.
    if (300..400).contains(&response.status()) {
        return Err(FetchError::NotHttps);
    }
    if request.request_status() != UrlrequestStatus::SUCCESS {
        return Err(FetchError::Failed);
    }
    match response.status() {
        200 => Ok(fetch.bytes),
        status => Err(FetchError::Status(u16::try_from(status).unwrap_or(0))),
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{allowed, picture_allowed, Fetch, Purpose, MODEL_STALL, MODEL_STEP};

    #[test]
    fn a_models_redirect_stays_on_its_host() {
        let now = Instant::now();
        let model = Purpose::Model {
            until: now,
            told: 0,
        };
        let from = format!("https://{}/a.bin", berilo_translate::catalogue::HOST);
        let same = format!("https://{}/b.bin", berilo_translate::catalogue::HOST);
        assert!(model.may_start(&from) && model.may_follow(&from, &same));
        for other in ["https://cdn.example/b.bin", "http://127.0.0.1/b.bin"] {
            assert!(!model.may_follow(&from, other), "{other}");
            assert!(Purpose::Data.may_follow(&from, other), "{other}");
        }
    }

    #[test]
    fn a_model_lasts_while_bytes_come_and_never_past_its_end() {
        let start = Instant::now();
        let until = start + Duration::from_secs(40);
        let mut fetch = Fetch {
            url: String::new(),
            hops: 0,
            bytes: vec![0; 10],
            max: usize::MAX,
            deadline: start,
            too_large: false,
            request: None,
            purpose: Purpose::Model { until, told: 0 },
        };
        assert_eq!(fetch.advanced(start), None);
        assert_eq!(fetch.deadline, start + MODEL_STALL);
        fetch.bytes = vec![0; MODEL_STEP];
        let late = start + Duration::from_secs(20);
        assert_eq!(fetch.advanced(late), Some(MODEL_STEP as u64));
        assert_eq!(fetch.deadline, until);
        assert_eq!(fetch.advanced(late), None, "told already");
        // A redirect starts its bytes and its progress anew.
        fetch.bytes = vec![0; 2 * MODEL_STEP];
        assert!(fetch.advanced(late).is_some());
        let mut fetch = fetch.hop("https://next.example/".to_owned());
        assert_eq!((fetch.hops, fetch.advanced(late)), (1, None));
        fetch.bytes = vec![0; MODEL_STEP];
        assert_eq!(fetch.advanced(late), Some(MODEL_STEP as u64));
    }

    #[test]
    fn fetches_are_https_or_loopback() {
        assert!(allowed("https://easylist.to/easylist/easylist.txt"));
        // Only under `cfg(test)` or the harness feature.
        assert!(allowed("http://127.0.0.1:8080/list.txt"));
        assert!(!allowed("http://easylist.to/easylist/easylist.txt"));
        assert!(!allowed("file:///etc/passwd"));
        assert!(!allowed("ftp://example.org/list"));
    }

    #[test]
    fn a_picture_is_fetched_from_public_hosts_only() {
        assert!(picture_allowed("https://cdn.example/o.jpg"));
        for url in [
            "http://cdn.example/o.jpg",
            "https://127.0.0.1/o.jpg",
            "https://192.168.1.1/o.jpg",
            "https://[::ffff:10.0.0.1]/o.jpg",
            "https://nas.local/o.jpg",
            "https://u:p@cdn.example/o.jpg",
            "HTTPS://127.0.0.1/o.jpg",
            " https://127.0.0.1/o.jpg",
            "ht\ttps://127.0.0.1/o.jpg",
            "data:image/png;base64,AA",
        ] {
            assert!(!picture_allowed(url), "{url}");
        }
    }
}
