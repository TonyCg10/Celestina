//! The image zoom's candidates (BER-29): generic rewrites of a thumbnail's address, their order, and whether two pictures are the same. Every address is hostile.

use std::net::{Ipv4Addr, Ipv6Addr};

use berilo_core::site::is_local_host;
use url::{Host, Url};

mod compare;
mod header;
mod viewer;

pub use compare::{Comparison, Look, Sample, Unseen, FETCHED_MAX, GREY_LEN, GREY_SIDE};
pub use header::{header, Header};
pub use viewer::{nameable, nameable_from, plan, Act, Media, Plan, Source};

/// No longer address is read or answered.
pub const URL_MAX: usize = 4096;
/// Candidates one answer carries.
pub const CANDIDATES_MAX: usize = 8;

/// Addresses read of each list of a search, whatever it holds.
const NAMED_MAX: usize = 8;
const PAGE_MAX: usize = 4;
const REWRITTEN_MAX: usize = 32;
/// Most pixels of a picture Berilo decodes to compare it: a photo of 4096 a
/// side. A larger one counts as not seen.
pub const PIXELS_MAX: u64 = 16 * 1024 * 1024;
/// Mean difference of two 32×32 greyscales, of 255, still the same picture.
const MEAN_DIFF_MAX: u8 = 12;
/// Query keys that ask a server for a size.
const SIZE_KEYS: [&str; 6] = ["w", "h", "width", "height", "resize", "fit"];

/// What the zoom shows and the pictures the page names for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Search {
    pub shown: String,
    pub width: u32,
    pub height: u32,
    /// The link, when it names an image.
    pub link: Option<String>,
    /// The `srcset` entries.
    pub named: Vec<String>,
    /// What the linked page names for itself.
    pub page: Vec<String>,
}

/// Where a candidate came from, in the order they are tried.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Link,
    Srcset,
    LinkedPage,
    Rewrite,
    Rules,
}

impl Kind {
    pub const ALL: [Self; 5] = [
        Self::Link,
        Self::Srcset,
        Self::LinkedPage,
        Self::Rewrite,
        Self::Rules,
    ];

    /// The name the page and the per-site memory know it by.
    pub fn name(self) -> &'static str {
        match self {
            Self::Link => "link",
            Self::Srcset => "srcset",
            Self::LinkedPage => "linked-page",
            Self::Rewrite => "rewrite",
            Self::Rules => "rules",
        }
    }

    /// Whether only a comparison says it is the picture on show: the page
    /// names its link and `srcset` for that image.
    pub fn needs_comparison(self) -> bool {
        !matches!(self, Self::Link | Self::Srcset)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub url: String,
    pub kind: Kind,
}

/// `url` normalised, without its fragment, when it is a web address without
/// credentials and short enough.
fn web(url: &str) -> Option<Url> {
    if url.len() > URL_MAX {
        return None;
    }
    let mut url = Url::parse(url).ok()?;
    let web = matches!(url.scheme(), "http" | "https")
        && url.username().is_empty()
        && url.password().is_none();
    url.set_fragment(None);
    (web && url.as_str().len() <= URL_MAX).then_some(url)
}

/// Whether the address is of the public network, as far as it says: a name is
/// not looked up, so one that leads to a private address passes.
fn public_v4(ip: Ipv4Addr) -> bool {
    let [first, second, ..] = ip.octets();
    let shared = first == 100 && (64..128).contains(&second);
    !is_local_host(&Host::Ipv4(ip)) && first != 0 && first < 224 && !shared
}

fn public_v6(ip: Ipv6Addr) -> bool {
    let s = ip.segments();
    let v4 = |high: u16, low: u16| {
        let ([a, b], [c, d]) = (high.to_be_bytes(), low.to_be_bytes());
        Ipv4Addr::new(a, b, c, d)
    };
    // An IPv4 address inside: mapped or compatible, NAT64, 6to4.
    let inner = match s {
        [0, 0, 0, 0, 0, 0 | 0xffff, high, low] | [0x64, 0xff9b, .., high, low] => {
            Some(v4(high, low))
        }
        [0x2002, high, low, ..] => Some(v4(high, low)),
        _ => None,
    };
    !is_local_host(&Host::Ipv6(ip)) && !ip.is_multicast() && inner.is_none_or(public_v4)
}

fn public(url: &Url) -> bool {
    match url.host() {
        Some(Host::Ipv4(ip)) => public_v4(ip),
        Some(Host::Ipv6(ip)) => public_v6(ip),
        Some(host) => !is_local_host(&host),
        None => false,
    }
}

/// Whether Berilo itself may fetch the picture at `url`, which a page chose:
/// `https`, no credentials, and a host that is not this machine's or its
/// network's. Each redirect is asked again.
pub fn fetchable(url: &str) -> bool {
    web(url).is_some_and(|url| url.scheme() == "https" && public(&url))
}

/// Leaves [`CANDIDATES_MAX`] by taking the last of the most numerous kind, so
/// that none is crowded out; the remembered kind gives last.
fn trim(kept: &mut Vec<Candidate>, remembered: Option<Kind>) {
    while kept.len() > CANDIDATES_MAX {
        let count = |kind: Kind| kept.iter().filter(|c| c.kind == kind).count();
        let kinds = kept.iter().map(|c| c.kind);
        let most = kinds.max_by_key(|kind| (Some(*kind) != remembered, count(*kind)));
        let Some(last) = kept.iter().rposition(|c| Some(c.kind) == most) else {
            return;
        };
        kept.remove(last);
    }
}

/// The candidates of a search: `https` and public hosts only, each address once and under the
/// first kind that names it, the shown one left out, those of the
/// `remembered` kind first, at most [`CANDIDATES_MAX`]. An address of
/// `rewritten` is a [`Kind::Rewrite`] when [`rewrites`] of the shown one
/// gives it, else [`Kind::Rules`].
pub fn order(search: &Search, rewritten: Vec<String>, remembered: Option<Kind>) -> Vec<Candidate> {
    let shown = web(&search.shown).map(String::from);
    let generic = rewrites(&search.shown);
    let link = search.link.iter().map(|url| (url, Some(Kind::Link)));
    let named = search.named.iter().take(NAMED_MAX);
    let named = named.map(|url| (url, Some(Kind::Srcset)));
    let page = search.page.iter().take(PAGE_MAX);
    let page = page.map(|url| (url, Some(Kind::LinkedPage)));
    let rewritten = rewritten.iter().take(REWRITTEN_MAX).map(|url| (url, None));

    let mut all: Vec<Candidate> = link
        .chain(named)
        .chain(page)
        .chain(rewritten)
        .filter_map(|(url, kind)| {
            let url = web(url).filter(|url| url.scheme() == "https" && public(url))?;
            let url = String::from(url);
            let kind = kind.unwrap_or(if generic.contains(&url) {
                Kind::Rewrite
            } else {
                Kind::Rules
            });
            Some(Candidate { url, kind })
        })
        .collect();
    all.sort_by_key(|c| c.kind);
    let mut kept: Vec<Candidate> = Vec::with_capacity(all.len());
    for one in all {
        if shown.as_ref() != Some(&one.url) && !kept.iter().any(|c| c.url == one.url) {
            kept.push(one);
        }
    }
    kept.sort_by_key(|c| Some(c.kind) != remembered);
    trim(&mut kept, remembered);
    kept
}

/// Whether `text` is one side of a size in a file name.
fn is_side(text: &str) -> bool {
    (1..=5).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit())
}

/// `name` of `name-800x450`.
fn before_size(stem: &str) -> Option<&str> {
    let (name, size) = stem.rsplit_once('-')?;
    let (w, h) = size.split_once('x')?;
    (!name.is_empty() && is_side(w) && is_side(h)).then_some(name)
}

/// The name of the file an address ends in, without its extension nor the
/// size a thumbnail carries (`-800x450` after it, `280px-` before it).
fn stem(url: &str) -> Option<String> {
    let url = web(url)?;
    let file = url.path_segments()?.rfind(|s| !s.is_empty())?;
    let stem = match file.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => file,
    };
    let stem = match stem.split_once("px-") {
        Some((width, name)) if is_side(width) && !name.is_empty() => name,
        _ => stem,
    };
    Some(before_size(stem).unwrap_or(stem).to_owned())
}

/// Whether two fetched or named pictures, by their sizes, are one: the aspect
/// within 2 %, and their mean difference within 12 of 255 or, when both could
/// not be fetched (`None`), the same file name.
pub fn same_picture(
    a: (u32, u32),
    b: (u32, u32),
    mean_diff: Option<u8>,
    a_url: &str,
    b_url: &str,
) -> bool {
    let cross = |w: u32, h: u32| u128::from(w) * u128::from(h);
    let (one, other) = (cross(b.0, a.1), cross(b.1, a.0));
    let sized = a.0 > 0 && a.1 > 0 && b.0 > 0 && b.1 > 0;
    if !sized || one.abs_diff(other) * 50 > other {
        return false;
    }
    match mean_diff {
        Some(diff) => diff <= MEAN_DIFF_MAX,
        None => stem(a_url).is_some_and(|name| stem(b_url) == Some(name)),
    }
}

/// `/thumb/a/ab/F.jpg/280px-F.jpg` (MediaWiki) is `/a/ab/F.jpg`.
fn without_thumb(url: &Url) -> Option<Url> {
    let mut parts: Vec<&str> = url.path().split('/').collect();
    let sized = parts.pop()?;
    let width = sized.find("px-")?.checked_sub(1)?;
    let (file, folders) = parts.split_last()?;
    let digit = sized.as_bytes().get(width)?.is_ascii_digit();
    if !digit || !file.contains('.') {
        return None;
    }
    let thumb = folders.iter().rposition(|part| *part == "thumb")?;
    parts.remove(thumb);
    let mut full = url.clone();
    full.set_path(&parts.join("/"));
    Some(full)
}

/// `photo-800x450.jpg` is `photo.jpg`.
fn without_suffix(url: &Url) -> Option<Url> {
    let (folder, file) = url.path().rsplit_once('/')?;
    let (stem, end) = file.rsplit_once('.')?;
    let name = before_size(stem)?;
    let mut full = url.clone();
    full.set_path(&format!("{folder}/{name}.{end}"));
    Some(full)
}

/// The address without the query keys that ask for a size.
fn without_size_query(url: &Url) -> Option<Url> {
    let pairs: Vec<&str> = url.query()?.split('&').collect();
    let kept: Vec<&str> = pairs
        .iter()
        .copied()
        .filter(|pair| {
            let key = pair.split_once('=').map_or(*pair, |(key, _)| key);
            !SIZE_KEYS.iter().any(|size| key.eq_ignore_ascii_case(size))
        })
        .collect();
    if kept.len() == pairs.len() {
        return None;
    }
    let mut full = url.clone();
    full.set_query((!kept.is_empty()).then(|| kept.join("&")).as_deref());
    Some(full)
}

/// Guesses at the full picture behind a thumbnail's address: every generic
/// rewrite at once, then each alone.
pub fn rewrites(url: &str) -> Vec<String> {
    let Some(base) = web(url) else {
        return Vec::new();
    };
    let steps = [without_thumb, without_suffix, without_size_query];
    let all = steps
        .iter()
        .fold(base.clone(), |url, step| step(&url).unwrap_or(url));
    let singles = steps.iter().filter_map(|step| step(&base));
    let mut found: Vec<String> = Vec::new();
    for one in std::iter::once(all).chain(singles) {
        let one = String::from(one);
        if one != base.as_str() && one.len() <= URL_MAX && !found.contains(&one) {
            found.push(one);
        }
    }
    found
}

#[cfg(test)]
mod tests;
