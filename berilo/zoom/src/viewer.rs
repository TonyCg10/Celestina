//! What the image zoom's keys and buttons do with the picture on show: copy,
//! save, and which addresses a page may name for that.

use url::Url;

use super::{public, web, URL_MAX};

/// What the viewer shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Media {
    Image,
    /// The clipboard keeps no animation: its address is what is copied.
    Gif,
    Video,
}

/// The picture on show, as the page says it: every field is hostile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub url: String,
    pub media: Media,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Copy,
    Save,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Plan {
    /// A download of the address (threat model 5.6).
    Save(String),
    CopyPicture(String),
    CopyAddress(String),
    /// A video in pieces (`blob:`) is no file.
    Blob,
    Refused,
}

/// `url` normalised, when a page may name it: `http(s)`, no credentials, a
/// public host and at most [`URL_MAX`] bytes.
pub fn nameable(url: &str) -> Option<String> {
    nameable_from(url, None)
}

/// [`nameable`], with the host of `page`, on its port, also taken: a page on a
/// local network names its own pictures, not another service of that host.
pub fn nameable_from(url: &str, page: Option<&Url>) -> Option<String> {
    web(url)
        .filter(|url| {
            public(url)
                || page.is_some_and(|page| {
                    page.host() == url.host()
                        && page.port_or_known_default() == url.port_or_known_default()
                })
        })
        .map(Url::into)
}

/// What `act` does with `source`. `frame` is the committed address of the
/// frame that shows it: what a video in pieces copies instead of its own.
pub fn plan(act: Act, source: &Source, frame: &str) -> Plan {
    let blob = source.url.len() <= URL_MAX && source.url.starts_with("blob:");
    if blob {
        return match act {
            Act::Save => Plan::Blob,
            Act::Copy => nameable(frame).map_or(Plan::Refused, Plan::CopyAddress),
        };
    }
    let Some(url) = nameable(&source.url) else {
        return Plan::Refused;
    };
    match (act, source.media) {
        (Act::Save, _) => Plan::Save(url),
        (Act::Copy, Media::Image) => Plan::CopyPicture(url),
        (Act::Copy, Media::Gif | Media::Video) => Plan::CopyAddress(url),
    }
}
