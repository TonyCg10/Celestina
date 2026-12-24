//! A tab: URL, title, state and the web-address rule for restored tabs.

use serde::{Deserialize, Serialize};

/// Longest URL a restored tab may carry (threat model 8.2).
pub const MAX_URL_BYTES: usize = 8 * 1024;
/// Longest title kept; longer ones are cut.
pub const MAX_TITLE_BYTES: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TabId(pub u64);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TabState {
    #[default]
    Live,
    Sleeping,
    Crashed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tab {
    pub id: TabId,
    pub url: String,
    #[serde(default)]
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub favicon: Option<String>,
    #[serde(default)]
    pub state: TabState,
    /// Seconds since the Unix epoch.
    #[serde(default)]
    pub last_active: u64,
    #[serde(default)]
    pub audio: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub split_partner: Option<TabId>,
    /// Vertical scroll in CSS pixels when slept; best effort.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scroll_y: Option<u32>,
    /// Keys this build does not know, written back untouched.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl Tab {
    pub fn new(id: TabId, url: impl Into<String>) -> Self {
        Self {
            id,
            url: url.into(),
            title: String::new(),
            favicon: None,
            state: TabState::Live,
            last_active: 0,
            audio: false,
            split_partner: None,
            scroll_y: None,
            extra: serde_json::Map::new(),
        }
    }
}

/// Whether a restored URL may load: `http:`, `https:` or `about:blank`, within the size cap.
pub fn is_restorable_url(url: &str) -> bool {
    if url.len() > MAX_URL_BYTES {
        return false;
    }
    let lower = |prefix: &str| {
        url.get(..prefix.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
    };
    lower("http:") || lower("https:") || url.eq_ignore_ascii_case("about:blank")
}

/// Cuts `title` to [`MAX_TITLE_BYTES`] on a character boundary.
pub fn clamp_title(title: &mut String) {
    if title.len() > MAX_TITLE_BYTES {
        let mut end = MAX_TITLE_BYTES;
        while !title.is_char_boundary(end) {
            end -= 1;
        }
        title.truncate(end);
    }
}
