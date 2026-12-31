//! Address bar suggestions: search row, open tabs, history and bookmarks, and the card that lists them.

use berilo_core::{
    omnibox::{self, Input},
    Bookmarks, History, HistoryEntry, TabId,
};
use celestina_app::{Key, ViewCx};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, View};

use crate::kit::{centred, display_host, floating_card, glyph, line, text_style};
use berilo_copy as copy;
use berilo_settings_ui as prefs_ui;

/// Rows any setting can ask for, the search row included.
pub const MAX_ROWS: usize = 12;
/// Longest typed text matched; the rest is ignored.
pub const MAX_QUERY_CHARS: usize = 256;
/// Card width (preview); token candidate.
pub const WIDTH: f32 = 520.0;
/// Row height with two lines (preview); token candidate.
pub const ROW_HEIGHT: f32 = 44.0;

/// What the person's settings let the card list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sources {
    pub tabs: bool,
    pub history: bool,
    pub bookmarks: bool,
    /// The search engine's own suggestions, asked while typing.
    pub engine: bool,
    /// Rows shown at most, the search row included.
    pub total: usize,
}

impl Default for Sources {
    fn default() -> Self {
        Self {
            tabs: true,
            history: true,
            bookmarks: true,
            engine: false,
            total: 8,
        }
    }
}

/// What bare words and keywords search with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Search {
    pub sources: Sources,
    pub keyword: String,
    pub name: String,
    pub template: String,
    /// The person's engines, keyword and template.
    pub own: Vec<(String, String)>,
}

impl Default for Search {
    fn default() -> Self {
        let engine = berilo_core::omnibox::DEFAULT_ENGINE;
        Self {
            sources: Sources::default(),
            keyword: engine.keyword.to_owned(),
            name: copy::ENGINE_DUCKDUCKGO.to_owned(),
            template: engine.template.to_owned(),
            own: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Suggestion {
    /// What typed text becomes: a search or an address to load.
    Search {
        text: String,
        engine: String,
        load: bool,
    },
    /// A text the search engine offered: only ever searched.
    Engine {
        text: String,
        engine: String,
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
    pub fn pick(&self, search: &Search) -> Option<Pick> {
        match self {
            Suggestion::Search { text, .. } => {
                match omnibox::interpret_with(text, &search.template, &search.own) {
                    Input::Load { url, .. } | Input::Search(url) => {
                        Some(Pick::Navigate(url.into()))
                    }
                    Input::Refused => None,
                }
            }
            Suggestion::Engine { text, .. } => {
                omnibox::search_url(&search.template, text).map(|url| Pick::Navigate(url.into()))
            }
            Suggestion::Tab { tab, .. } => Some(Pick::Switch(*tab)),
            Suggestion::History { url, .. } | Suggestion::Bookmark { url, .. } => {
                Some(Pick::Navigate(url.clone()))
            }
        }
    }

    pub fn icon(&self) -> &'static str {
        match self {
            Suggestion::Search { .. } | Suggestion::Engine { .. } => "search",
            Suggestion::Tab { .. } => "app-window",
            Suggestion::History { .. } => "clock-arrow-up",
            Suggestion::Bookmark { .. } => "star",
        }
    }

    pub(crate) fn title(&self) -> &str {
        match self {
            Suggestion::Search { text, .. } | Suggestion::Engine { text, .. } => text,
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

    pub(crate) fn subtitle(&self) -> String {
        match self {
            Suggestion::Search { engine, load, .. } => {
                if *load {
                    copy::GO_TO_ADDRESS.to_owned()
                } else {
                    copy::search_with(engine)
                }
            }
            Suggestion::Engine { engine, .. } => copy::search_with(engine),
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

/// The name of the engine `text` goes to: a keyword's, else the chosen one's.
fn searched_with(text: &str, search: &Search) -> String {
    let keyword = text.split_once(' ').map_or("", |(k, _)| k);
    let house = copy::SETTINGS_TEXTS
        .engines
        .iter()
        .find(|(k, _)| *k == keyword);
    match house {
        Some((_, name)) => (*name).to_owned(),
        None if search.own.iter().any(|(k, _)| k == keyword) => keyword.to_owned(),
        None => search.name.clone(),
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
    search: &Search,
) -> Vec<Suggestion> {
    let text: String = text.trim().chars().take(MAX_QUERY_CHARS).collect();
    if text.is_empty() {
        return Vec::new();
    }
    let needle = text.to_lowercase();
    // At eight rows: three tabs, four visits and three bookmarks.
    let from = search.sources;
    let share = |on: bool, of_eight: usize| {
        if on {
            (of_eight * from.total).div_ceil(8)
        } else {
            0
        }
    };
    let (max_tabs, max_history, max_bookmarks) = (
        share(from.tabs, 3),
        share(from.history, 4),
        share(from.bookmarks, 3),
    );
    let mut out = Vec::new();
    match omnibox::interpret_with(&text, &search.template, &search.own) {
        Input::Load { .. } => {
            out.push(Suggestion::Search {
                text: text.clone(),
                engine: String::new(),
                load: true,
            });
        }
        Input::Search(_) => {
            out.push(Suggestion::Search {
                text: text.clone(),
                engine: searched_with(&text, search),
                load: false,
            });
        }
        Input::Refused => {}
    }
    let mut seen: Vec<&str> = Vec::new();
    for (tab, title, url) in tabs {
        if out.len() >= from.total || seen.len() >= max_tabs {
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
        if out.len() >= from.total || added >= max_history {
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
        if out.len() >= from.total || added >= max_bookmarks {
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

/// Puts the search engine's `texts` under the search row of `items`, within
/// the rows the settings allow, and returns how many came in.
pub fn add_engine(items: &mut Vec<Suggestion>, texts: Vec<String>, search: &Search) -> usize {
    let Some(Suggestion::Search {
        text, load: false, ..
    }) = items.first()
    else {
        return 0;
    };
    let typed = text.clone();
    let rows: Vec<Suggestion> = texts
        .into_iter()
        .filter(|t| *t != typed)
        .map(|text| Suggestion::Engine {
            text,
            engine: search.name.clone(),
        })
        .take(search.sources.total.saturating_sub(1))
        .collect();
    let added = rows.len();
    items.splice(1..1, rows);
    items.truncate(search.sources.total);
    added
}

pub fn k_suggestion(i: usize) -> Key {
    Key::indexed("suggestion", i as u64)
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
        .padding(cx.theme.metrics.plate_padding)
        .width(width)
        .fades_in()
        .absolute(at.0, at.1);
    for (i, item) in items.iter().enumerate() {
        let mut row = centred(view::row(k_suggestion(i)))
            .height(ROW_HEIGHT)
            .radius(cx.theme.radius_button)
            .padding_xy(10.0, 0.0) // style: allow off the spacing ladder
            .gap(10.0) // style: allow off the spacing ladder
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
            row = prefs_ui::current(row, cx.theme.radius_button);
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
            .height(32.0) // style: allow fixed geometry
            .padding_xy(10.0, 0.0) // style: allow off the spacing ladder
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
            &Search::default(),
        );
        assert!(matches!(items[0], Suggestion::Search { .. }));
        assert_eq!(
            items[1].pick(&Search::default()),
            Some(Pick::Switch(TabId(7)))
        );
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
            &Search::default(),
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
            &Search::default()
        )
        .is_empty());
    }
}
