//! Explorar: the featured applications, the categories with their counts and the news in
//! Flathub, read from the catalog on a worker and drawn as one scrolling column.

pub mod featured;

use celestina_app::{TickCx, UiEvent, ViewCx};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{icon, size};
use celestina_ui::{view, Align, Justify, Key, Plate, View};
use malaquita_core::{alpm_read::PackageDb, search::Hit};
use taffy::{LengthPercentage, LengthPercentageAuto};

use crate::{
    copy,
    rows::{hit_chips, hit_row, row_key},
    source::Library,
    widgets::{blank, chips, column, id_of, labelled, note, plate, style, tile, Scroller},
};
use featured::{CATEGORIES, FEATURED};

/// The most applications «Novedades en Flathub» lists.
const NEWS_ROWS: usize = 8;
/// A featured card's height, a category tile's height and the least width of a category tile.
const FEATURED_HEIGHT: f32 = 132.0;
const CATEGORY_HEIGHT: f32 = 56.0;
const CATEGORY_MIN_WIDTH: f32 = 160.0;
/// Under this width the featured cards stack.
const FEATURED_ROW_MIN: f32 = 540.0;

const FEATURED_ROW: &str = "malaquita-featured";
const CATEGORY_ROW: &str = "malaquita-category";
const NEWS_ROW: &str = "malaquita-news";

/// What the catalog says Explorar shows.
#[derive(Clone, Debug, Default)]
pub struct ExploreData {
    pub featured: Vec<Hit>,
    /// Each category's index in [`CATEGORIES`] and how many applications it holds.
    pub categories: Vec<(usize, usize)>,
    pub news: Vec<Hit>,
    /// Applications with a repository package, and with a Flatpak ref.
    pub repo_apps: usize,
    pub flathub_apps: usize,
}

/// Reads Explorar's data from the catalog; blocks on `db`.
pub fn build(library: &Library, db: &dyn PackageDb) -> ExploreData {
    let apps = library.catalog.apps();
    let featured = FEATURED
        .iter()
        .filter_map(|slot| {
            slot.keys
                .iter()
                .find_map(|key| apps.iter().find(|entry| entry.key == *key))
        })
        .filter_map(|entry| malaquita_core::search::app_hit(entry, db))
        .collect();
    let categories = CATEGORIES
        .iter()
        .enumerate()
        .map(|(at, category)| {
            let count = apps
                .iter()
                .filter(|entry| entry.categories.iter().any(|c| c == category.key))
                .count();
            (at, count)
        })
        .collect();
    // The catalog carries no release date yet, so «novedades» keep the catalog's order.
    let news = apps
        .iter()
        .filter(|entry| !entry.flatpaks.is_empty())
        .filter_map(|entry| malaquita_core::search::app_hit(entry, db))
        .take(NEWS_ROWS)
        .collect();
    ExploreData {
        featured,
        categories,
        news,
        repo_apps: apps.iter().filter(|e| !e.packages.is_empty()).count(),
        flathub_apps: apps.iter().filter(|e| !e.flatpaks.is_empty()).count(),
    }
}

/// What a click on Explorar asks the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Open the card of this application.
    OpenCard(String),
    /// List the applications of the category with this AppStream key.
    OpenCategory(&'static str),
}

/// The page's state.
#[derive(Debug, Default)]
pub struct Explore {
    data: Option<ExploreData>,
    scroller: Scroller,
}

impl Explore {
    pub fn new() -> Explore {
        Explore::default()
    }

    pub fn loaded(&mut self, data: ExploreData) {
        self.data = Some(data);
    }

    pub fn data(&self) -> Option<&ExploreData> {
        self.data.as_ref()
    }

    /// The status line after the title.
    pub fn status(&self) -> Option<String> {
        self.data
            .as_ref()
            .map(|data| copy::explore::status(data.repo_apps, data.flathub_apps))
    }

    fn scroll_key() -> Key {
        Key::named("malaquita-explore-scroll")
    }

    /// The wheel, or a click on a card, a category or a news row.
    pub fn event(&mut self, ev: &UiEvent) -> Option<Action> {
        let data = self.data.as_ref()?;
        match ev {
            UiEvent::Click(key) | UiEvent::Activate(key) => {
                let hits = |prefix, list: &[Hit]| {
                    (0..list.len())
                        .find(|at| row_key(prefix, *at) == *key)
                        .map(|at| Action::OpenCard(list[at].id.clone()))
                };
                hits(FEATURED_ROW, &data.featured)
                    .or_else(|| hits(NEWS_ROW, &data.news))
                    .or_else(|| {
                        data.categories
                            .iter()
                            .enumerate()
                            .find(|(at, _)| row_key(CATEGORY_ROW, *at) == *key)
                            .map(|(_, (index, _))| Action::OpenCategory(CATEGORIES[*index].key))
                    })
            }
            _ => {
                self.scroller.event(ev);
                None
            }
        }
    }

    pub fn tick(&mut self, cx: &mut TickCx<'_>) {
        self.scroller.tick(Self::scroll_key(), cx);
    }

    /// The page for an area `area` px.
    pub fn view(&self, area: (f32, f32), cx: &ViewCx<'_>) -> View {
        let theme = cx.theme;
        let Some(data) = &self.data else {
            return blank(
                "malaquita-explore-loading",
                "view-grid",
                true,
                copy::explore::LOADING_TITLE,
                copy::explore::LOADING_TEXT,
                None,
                cx,
            );
        };
        let width = area.0;
        let mut col = column(Key::named("malaquita-explore-col"), width, theme);
        if !data.featured.is_empty() {
            col = col.child(labelled(
                Key::named("malaquita-explore-featured"),
                copy::explore::FEATURED,
                featured_block(&data.featured, width, cx),
                cx,
            ));
        }
        col = col.child(labelled(
            Key::named("malaquita-explore-categories"),
            copy::explore::CATEGORIES,
            category_block(&data.categories, width, cx),
            cx,
        ));
        if !data.news.is_empty() {
            let inner = width - 2.0 * theme.metrics.plate_padding;
            let rows: Vec<View> = data
                .news
                .iter()
                .enumerate()
                .map(|(at, hit)| hit_row(NEWS_ROW, at, hit, inner, true, cx))
                .collect();
            col = col.child(labelled(
                Key::named("malaquita-explore-news-section"),
                copy::explore::NEWS,
                plate(Key::named("malaquita-explore-news"), rows, width, cx),
                cx,
            ));
        }
        col = col.child(note(
            Key::named("malaquita-explore-note"),
            "info",
            copy::explore::NEWS_NOTE,
            width,
            cx,
        ));
        self.scroller.view(Self::scroll_key(), col, area.1)
    }
}

/// The featured cards: three in a row, or stacked in a narrow page.
fn featured_block(featured: &[Hit], width: f32, cx: &ViewCx<'_>) -> View {
    let gap = cx.theme.spacing.md;
    let per_row = if width < FEATURED_ROW_MIN { 1 } else { 3 };
    let cell = (width - (per_row as f32 - 1.0) * gap) / per_row as f32;
    let mut block = view::col(Key::named("malaquita-featured-block")).gap(gap);
    for (line, group) in featured.chunks(per_row).enumerate() {
        let mut row = view::row(Key::indexed("malaquita-featured-line", line as u64)).gap(gap);
        for (offset, hit) in group.iter().enumerate() {
            row = row.child(featured_card(line * per_row + offset, hit, cell, cx));
        }
        block = block.child(row);
    }
    block
}

fn featured_card(at: usize, hit: &Hit, width: f32, cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let seed = id_of(&hit.id);
    let name = style(
        theme.type_scale.title,
        Weight::Semibold,
        false,
        Role::TextHi,
    );
    let summary = style(
        theme.type_scale.row_secondary,
        Weight::Regular,
        false,
        Role::TextLo,
    );
    let mut card = view::col(row_key(FEATURED_ROW, at))
        .width(width)
        .radius(theme.radius_lg)
        .fill(Role::Card)
        .glass_plate()
        .gap(theme.spacing.sm)
        .clip()
        .plate(Plate::Row)
        .interactive()
        .focusable()
        .label(hit.name.clone())
        .child(tile(
            Key::indexed("malaquita-featured-tile", seed),
            hit.icon.as_ref(),
            "app-window",
            size::GLYPH_TILE_LG,
        ))
        .child(
            view::text(
                Key::indexed("malaquita-featured-name", seed),
                &hit.name,
                name,
            )
            .elide(),
        )
        .child(
            view::text(
                Key::indexed("malaquita-featured-summary", seed),
                &hit.summary,
                summary,
            )
            .elide(),
        )
        .child(chips("malaquita-featured-chips", seed, &hit_chips(hit), cx));
    card.style.min_size.height = LengthPercentageAuto::length(FEATURED_HEIGHT);
    card.style.padding.left = LengthPercentage::length(theme.spacing.md);
    card.style.padding.right = LengthPercentage::length(theme.spacing.md);
    card.style.padding.top = LengthPercentage::length(theme.spacing.md);
    card.style.padding.bottom = LengthPercentage::length(theme.spacing.md);
    card
}

/// The category tiles in a grid of up to three columns.
fn category_block(categories: &[(usize, usize)], width: f32, cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let gap = theme.spacing.sm;
    let columns = (((width + gap) / (CATEGORY_MIN_WIDTH + gap)) as usize).clamp(1, 3);
    let cell = (width - (columns as f32 - 1.0) * gap) / columns as f32;
    let mut block = view::col(Key::named("malaquita-category-block")).gap(gap);
    for (line, group) in categories.chunks(columns).enumerate() {
        let mut row = view::row(Key::indexed("malaquita-category-line", line as u64)).gap(gap);
        for (offset, (index, count)) in group.iter().enumerate() {
            let at = line * columns + offset;
            let category = &CATEGORIES[*index];
            let title = copy::category::title(category.key);
            let seed = id_of(category.key);
            let first = style(
                theme.type_scale.row_title,
                Weight::Semibold,
                false,
                Role::TextHi,
            );
            let second = style(
                theme.type_scale.caption,
                Weight::Regular,
                false,
                Role::TextLo,
            );
            let text = view::col(Key::indexed("malaquita-category-text", seed))
                .grow()
                .min_width(0.0)
                .child(
                    view::text(Key::indexed("malaquita-category-title", seed), title, first)
                        .elide(),
                )
                .child(
                    view::text(
                        Key::indexed("malaquita-category-count", seed),
                        &copy::explore::app_count(*count),
                        second,
                    )
                    .elide(),
                );
            let tile_view = view::row(Key::indexed("malaquita-category-glyph", seed))
                .size(size::GLYPH_TILE, size::GLYPH_TILE)
                .shrink(0.0)
                .radius(size::GLYPH_TILE / 4.0)
                .fill(Role::ControlFill)
                .align(Align::Center)
                .justify(Justify::Center)
                .child(view::icon(
                    Key::indexed("malaquita-category-icon", seed),
                    category.icon,
                    icon::MD,
                ));
            row = row.child(
                view::row(row_key(CATEGORY_ROW, at))
                    .width(cell)
                    .height(CATEGORY_HEIGHT)
                    .radius(theme.radius_lg)
                    .fill(Role::Card)
                    .glass_plate()
                    .gap(theme.spacing.md)
                    .padding_xy(theme.spacing.md, 0.0)
                    .align(Align::Center)
                    .plate(Plate::Row)
                    .interactive()
                    .focusable()
                    .label(title)
                    .child(tile_view)
                    .child(text),
            );
        }
        block = block.child(row);
    }
    block
}
