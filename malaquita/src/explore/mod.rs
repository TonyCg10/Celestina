//! Explorar: the featured applications, the categories with their counts and the news in
//! Flathub, read from the catalog on a worker and drawn as one scrolling column.

pub mod featured;

use celestina_app::{TickCx, UiEvent, ViewCx};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{icon, size, spacing};
use celestina_ui::{view, Key, Plate, View};
use malaquita_core::{alpm_read::PackageDb, search::Hit};
use taffy::{AlignItems, LengthPercentage};

use crate::{
    copy,
    rows::{hit_chips, hit_row, row_key},
    source::Library,
    widgets::{
        card_height, chips, column_width, hint, id_of, label, note_height, plate, style, tile,
        Scroller, BLOCK_GAP, LABEL_HEIGHT, TALL_ROW,
    },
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
            return crate::widgets::blank(
                "malaquita-explore-loading",
                "loader-circle",
                copy::explore::LOADING_TITLE,
                copy::explore::LOADING_TEXT,
                Vec::new(),
                area,
                theme,
            );
        };
        let width = column_width(area.0);
        let mut total = 0.0;
        let mut col = view::col(Key::named("malaquita-explore-col"))
            .width(width)
            .gap(BLOCK_GAP);
        if !data.featured.is_empty() {
            col = col.child(label(
                Key::named("malaquita-explore-featured-label"),
                copy::explore::FEATURED,
                cx,
            ));
            total += LABEL_HEIGHT + BLOCK_GAP;
            let (view, height) = featured_block(&data.featured, width, cx);
            col = col.child(view);
            total += height + BLOCK_GAP;
        }
        col = col.child(label(
            Key::named("malaquita-explore-categories-label"),
            copy::explore::CATEGORIES,
            cx,
        ));
        let (view, height) = category_block(&data.categories, width, cx);
        col = col.child(view);
        total += LABEL_HEIGHT + BLOCK_GAP + height + BLOCK_GAP;
        if !data.news.is_empty() {
            col = col.child(label(
                Key::named("malaquita-explore-news-label"),
                copy::explore::NEWS,
                cx,
            ));
            let inner = width - 2.0 * spacing::CARD_INSET;
            let rows: Vec<View> = data
                .news
                .iter()
                .enumerate()
                .map(|(at, hit)| hit_row(NEWS_ROW, at, hit, inner, true, cx))
                .collect();
            total += LABEL_HEIGHT + BLOCK_GAP + card_height(rows.len(), TALL_ROW) + BLOCK_GAP;
            col = col.child(plate(Key::named("malaquita-explore-news"), rows, width, cx));
        }
        col = col.child(hint(
            Key::named("malaquita-explore-note"),
            "info",
            copy::explore::NEWS_NOTE,
            width,
            theme,
        ));
        total += note_height(copy::explore::NEWS_NOTE, width, theme) + spacing::LG;
        self.scroller.view(Self::scroll_key(), col, total, area.1)
    }
}

/// The featured cards: three in a row, or stacked in a narrow page. Returns the block and its height.
fn featured_block(featured: &[Hit], width: f32, cx: &ViewCx<'_>) -> (View, f32) {
    let theme = cx.theme;
    let stacked = width < FEATURED_ROW_MIN;
    let per_row = if stacked { 1 } else { 3 };
    let cell = (width - (per_row as f32 - 1.0) * spacing::CARD_GAP) / per_row as f32;
    let mut block = view::col(Key::named("malaquita-featured-block")).gap(spacing::CARD_GAP);
    let mut height = 0.0;
    for (line, group) in featured.chunks(per_row).enumerate() {
        let mut row =
            view::row(Key::indexed("malaquita-featured-line", line as u64)).gap(spacing::CARD_GAP);
        for (offset, hit) in group.iter().enumerate() {
            let at = line * per_row + offset;
            row = row.child(featured_card(at, hit, cell, cx));
        }
        block = block.child(row);
        height += FEATURED_HEIGHT + if line > 0 { spacing::CARD_GAP } else { 0.0 };
    }
    let _ = theme;
    (block, height)
}

fn featured_card(at: usize, hit: &Hit, width: f32, cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let seed = id_of(&hit.id);
    let inner = width - 2.0 * spacing::MD;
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
        .height(FEATURED_HEIGHT)
        .radius(theme.radius_lg)
        .fill(Role::Card)
        .gap(spacing::SM)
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
        .child(view::text(
            Key::indexed("malaquita-featured-name", seed),
            &celestina_app::table::cut_to_width(&hit.name, name.size, inner),
            name,
        ))
        .child(view::text(
            Key::indexed("malaquita-featured-summary", seed),
            &celestina_app::table::cut_to_width(&hit.summary, summary.size, inner),
            summary,
        ))
        .child(chips(
            "malaquita-featured-chips",
            seed,
            &hit_chips(hit),
            theme,
        ));
    card.style.padding.left = LengthPercentage::length(spacing::MD);
    card.style.padding.right = LengthPercentage::length(spacing::MD);
    card.style.padding.top = LengthPercentage::length(spacing::MD);
    card
}

/// The category tiles in a grid of up to three columns. Returns the block and its height.
fn category_block(categories: &[(usize, usize)], width: f32, cx: &ViewCx<'_>) -> (View, f32) {
    let theme = cx.theme;
    let columns =
        (((width + spacing::SM) / (CATEGORY_MIN_WIDTH + spacing::SM)) as usize).clamp(1, 3);
    let cell = (width - (columns as f32 - 1.0) * spacing::SM) / columns as f32;
    let mut block = view::col(Key::named("malaquita-category-block")).gap(spacing::SM);
    let mut height = 0.0;
    for (line, group) in categories.chunks(columns).enumerate() {
        let mut row =
            view::row(Key::indexed("malaquita-category-line", line as u64)).gap(spacing::SM);
        for (offset, (index, count)) in group.iter().enumerate() {
            let at = line * columns + offset;
            let category = &CATEGORIES[*index];
            let title = copy::category::title(category.key);
            let seed = id_of(category.key);
            let room = (cell - 2.0 * spacing::MD - size::GLYPH_TILE - spacing::MD).max(0.0);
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
                .width(room)
                .clip()
                .child(view::text(
                    Key::indexed("malaquita-category-title", seed),
                    &celestina_app::table::cut_to_width(title, first.size, room),
                    first,
                ))
                .child(view::text(
                    Key::indexed("malaquita-category-count", seed),
                    &copy::explore::app_count(*count),
                    second,
                ));
            let mut tile_view = view::row(Key::indexed("malaquita-category-glyph", seed))
                .size(size::GLYPH_TILE, size::GLYPH_TILE)
                .radius(size::GLYPH_TILE / 4.0)
                .fill(Role::ControlFill)
                .child(view::icon(
                    Key::indexed("malaquita-category-icon", seed),
                    category.icon,
                    icon::MD,
                ));
            tile_view.style.align_items = AlignItems::CENTER;
            tile_view.style.justify_content = taffy::JustifyContent::CENTER;
            let mut tile_node = view::row(row_key(CATEGORY_ROW, at))
                .width(cell)
                .height(CATEGORY_HEIGHT)
                .radius(theme.radius_lg)
                .fill(Role::Card)
                .gap(spacing::MD)
                .plate(Plate::Row)
                .interactive()
                .focusable()
                .label(title)
                .child(tile_view)
                .child(text);
            tile_node.style.align_items = AlignItems::CENTER;
            tile_node.style.padding.left = LengthPercentage::length(spacing::MD);
            tile_node.style.padding.right = LengthPercentage::length(spacing::MD);
            row = row.child(tile_node);
        }
        block = block.child(row);
        height += CATEGORY_HEIGHT + if line > 0 { spacing::SM } else { 0.0 };
    }
    (block, height)
}
