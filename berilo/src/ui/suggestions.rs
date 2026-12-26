//! Address bar suggestions: search row, open tabs, history and bookmarks, and the card that lists them.

use berilo_core::{
    omnibox::{self, Engine, Input},
    Bookmarks, History, HistoryEntry, TabId,
};
use celestina_app::{Key, ViewCx};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, View};

use super::{
    address::k_suggestion, centred, display_host, floating_card, glyph, line, text_style,
    POPOVER_PAD,
};
use crate::copy;

/// Rows shown at most, the search row included.
pub const MAX_ROWS: usize = 8;
const MAX_TABS: usize = 3;
const MAX_HISTORY: usize = 4;
const MAX_BOOKMARKS: usize = 3;
/// Longest typed text matched; the rest is ignored.
pub const MAX_QUERY_CHARS: usize = 256;
/// Card width (preview); token candidate.
pub const WIDTH: f32 = 520.0;
/// Row height with two lines (preview); token candidate.
pub const ROW_HEIGHT: f32 = 44.0;

#[derive(Clone, Debug, PartialEq)]
pub enum Suggestion {
    /// What typed text becomes: a search or an address to load.
    Search {
        text: String,
        engine: &'static str,
        load: bool,
    },
    Tab {
        tab: TabId,
        title: String,
        url: String,
    },
    History {
        title: String,
        url: String,
    },
    Bookmark {
        title: String,
        url: String,
    },
}

/// What picking a suggestion does.
#[derive(Clone, Debug, PartialEq)]
pub enum Pick {
    Navigate(String),
    Switch(TabId),
}

impl Suggestion {
    pub fn pick(&self, default: Engine) -> Option<Pick> {
        match self {
            Suggestion::Search { text, .. } => match omnibox::interpret_with(text, default) {
                Input::Load { url, .. } | Input::Search(url) => Some(Pick::Navigate(url.into())),
                Input::Refused => None,
            },
            Suggestion::Tab { tab, .. } => Some(Pick::Switch(*tab)),
            Suggestion::History { url, .. } | Suggestion::Bookmark { url, .. } => {
                Some(Pick::Navigate(url.clone()))
            }
        }
    }

    pub fn icon(&self) -> &'static str {
        match self {
            Suggestion::Search { .. } => "search",
            Suggestion::Tab { .. } => "app-window",
            Suggestion::History { .. } => "clock-arrow-up",
            Suggestion::Bookmark { .. } => "star",
        }
    }

    fn title(&self) -> &str {
        match self {
            Suggestion::Search { text, .. } => text,
            Suggestion::Tab { title, url, .. }
            | Suggestion::History { title, url }
            | Suggestion::Bookmark { title, url } => {
                if title.is_empty() {
                    url
                } else {
                    title
                }
            }
        }
    }

    fn subtitle(&self) -> String {
        match self {
            Suggestion::Search { engine, load, .. } => {
                if *load {
                    copy::GO_TO_ADDRESS.to_owned()
                } else {
                    copy::search_with(engine)
                }
            }
            Suggestion::Tab { url, .. } => copy::go_to_tab(&display_host(url)),
            Suggestion::History { url, .. } => bare(url),
            Suggestion::Bookmark { url, .. } => copy::bookmark_of(&display_host(url)),
        }
    }
}

/// An address without its scheme and trailing slash, as the preview lists history.
fn bare(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    rest.strip_suffix('/').unwrap_or(rest).to_owned()
}

fn engine_name(url: &url::Url) -> &'static str {
    let host = url.host_str().unwrap_or("");
    if host.ends_with("google.com") {
        "Google"
    } else if host.ends_with("wikipedia.org") {
        "Wikipedia"
    } else if host.ends_with("youtube.com") {
        "YouTube"
    } else {
        "DuckDuckGo"
    }
}

/// What the typed `text` offers: the search row, then open tabs (`tabs` is
/// id, title and URL), history (the file's and this run's `visited`) and
/// bookmarks; an address appears once.
pub fn suggest(
    text: &str,
    tabs: &[(TabId, &str, &str)],
    history: &History,
    visited: &[HistoryEntry],
    bookmarks: &Bookmarks,
    default: Engine,
) -> Vec<Suggestion> {
    let text: String = text.trim().chars().take(MAX_QUERY_CHARS).collect();
    if text.is_empty() {
        return Vec::new();
    }
    let needle = text.to_lowercase();
    let mut out = Vec::new();
    match omnibox::interpret_with(&text, default) {
        Input::Load { .. } => {
            out.push(Suggestion::Search {
                text: text.clone(),
                engine: "",
                load: true,
            });
        }
        Input::Search(url) => {
            out.push(Suggestion::Search {
                text: text.clone(),
                engine: engine_name(&url),
                load: false,
            });
        }
        Input::Refused => {}
    }
    let mut seen: Vec<&str> = Vec::new();
    for (tab, title, url) in tabs {
        if out.len() >= MAX_ROWS || seen.len() >= MAX_TABS {
            break;
        }
        let hit = url.to_lowercase().contains(&needle) || title.to_lowercase().contains(&needle);
        if hit && *url != "about:blank" && !seen.contains(url) {
            seen.push(url);
            out.push(Suggestion::Tab {
                tab: *tab,
                title: (*title).to_owned(),
                url: (*url).to_owned(),
            });
        }
    }
    let mut added = 0;
    let mut recent: Vec<&HistoryEntry> = history.matches(&needle, MAX_QUERY_CHARS);
    recent.extend(visited.iter().filter(|e| {
        e.url.to_lowercase().contains(&needle) || e.title.to_lowercase().contains(&needle)
    }));
    recent.sort_by(|a, b| b.time.cmp(&a.time).then(b.visits.cmp(&a.visits)));
    for entry in recent {
        if out.len() >= MAX_ROWS || added >= MAX_HISTORY {
            break;
        }
        if !seen.contains(&entry.url.as_str()) {
            seen.push(&entry.url);
            added += 1;
            out.push(Suggestion::History {
                title: entry.title.clone(),
                url: entry.url.clone(),
            });
        }
    }
    let mut added = 0;
    for (title, url) in bookmarks.matches(&needle, MAX_QUERY_CHARS) {
        if out.len() >= MAX_ROWS || added >= MAX_BOOKMARKS {
            break;
        }
        if !seen.contains(&url) {
            seen.push(url);
            added += 1;
            out.push(Suggestion::Bookmark {
                title: title.to_owned(),
                url: url.to_owned(),
            });
        }
    }
    out
}

pub fn k_card() -> Key {
    Key::named("suggestions")
}

/// The card under the address bar: the rows and the hint line.
pub fn card(
    items: &[Suggestion],
    selected: usize,
    at: (f32, f32),
    width: f32,
    cx: &ViewCx<'_>,
) -> View {
    let mut card = floating_card(view::col(k_card()), cx)
        .padding(POPOVER_PAD)
        .width(width)
        .fades_in()
        .absolute(at.0, at.1);
    for (i, item) in items.iter().enumerate() {
        let mut row = centred(view::row(k_suggestion(i)))
            .height(ROW_HEIGHT)
            .radius(10.0)
            .padding_xy(10.0, 0.0)
            .gap(10.0)
            .interactive()
            .child(glyph(
                Key::named("suggestion-icon"),
                item.icon(),
                20.0,
                Role::TextHi,
            ))
            .child(
                view::col(Key::named("suggestion-text"))
                    .grow()
                    .child(line(
                        Key::named("suggestion-title"),
                        item.title(),
                        width - 80.0,
                        cx.theme.type_scale.row_secondary,
                        Weight::Regular,
                        Role::TextHi,
                    ))
                    .child(line(
                        Key::named("suggestion-sub"),
                        &item.subtitle(),
                        width - 80.0,
                        cx.theme.type_scale.caption,
                        Weight::Regular,
                        Role::TextFaint,
                    )),
            );
        if i == selected {
            row = row.fill(Role::AccentSoft);
        }
        card = card.child(row);
    }
    card.child(
        view::row(Key::named("suggestions-divider"))
            .height(1.0)
            .fill(Role::Divider),
    )
    .child(
        centred(view::row(Key::named("suggestions-hint")))
            .height(32.0)
            .padding_xy(10.0, 0.0)
            .child(view::text(
                Key::named("suggestions-hint-text"),
                copy::SUGGEST_HINT,
                text_style(
                    cx.theme.type_scale.caption,
                    Weight::Regular,
                    Role::TextFaint,
                ),
            )),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use berilo_core::omnibox::DEFAULT_ENGINE;

    const NOW: u64 = 1_700_000_000;

    fn history_of(name: &str, rows: &[(&str, &str)]) -> History {
        let dir = std::env::temp_dir().join(format!("berilo-sugg-{}-{name}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("historial.tsv");
        let mut text = String::new();
        for (url, title) in rows {
            text.push_str(&format!("{NOW}\t{url}\t{title}\t1\n"));
        }
        let _ = std::fs::write(&path, text);
        let history = History::load(&path, NOW).unwrap_or_default();
        let _ = std::fs::remove_dir_all(&dir);
        history
    }

    #[test]
    fn suggest_open_tab_first() {
        let history = history_of(
            "first",
            &[("https://github.com/toni/celestina/pulls", "Pull requests")],
        );
        let tabs = [(TabId(7), "Pull request #318", "https://github.com/pull/318")];
        let items = suggest(
            "pull",
            &tabs,
            &history,
            &[],
            &Bookmarks::default(),
            DEFAULT_ENGINE,
        );
        assert!(matches!(items[0], Suggestion::Search { .. }));
        assert_eq!(items[1].pick(DEFAULT_ENGINE), Some(Pick::Switch(TabId(7))));
        assert!(matches!(items[2], Suggestion::History { .. }));
    }

    #[test]
    fn open_tab_hides_the_same_address_in_history() {
        let history = history_of("dup", &[("https://a.example/x", "Page x")]);
        let tabs = [(TabId(1), "Page x", "https://a.example/x")];
        let items = suggest(
            "page",
            &tabs,
            &history,
            &[],
            &Bookmarks::default(),
            DEFAULT_ENGINE,
        );
        assert_eq!(items.len(), 2);
    }

    #[test]
    fn nothing_typed_offers_nothing() {
        assert!(suggest(
            "  ",
            &[],
            &History::default(),
            &[],
            &Bookmarks::default(),
            DEFAULT_ENGINE
        )
        .is_empty());
    }
}
