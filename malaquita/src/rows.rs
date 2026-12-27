//! The row of a result list: the tile, the name and summary, the chips of the origins and
//! the state. Explorar's news and the search results share it.

use celestina_app::ViewCx;
use celestina_app_pieces::{row, Cut, Lead, RowSpec, Tone};
use celestina_paint::Role;
use celestina_tokens::generated::{icon, size};
use celestina_ui::{view, Key, View};
use malaquita_core::search::{Hit, Origin};

use crate::{
    copy,
    widgets::{chips, id_of, tile},
};

/// A narrower row keeps the words and drops the chips.
const CHIPS_FROM: f32 = 420.0;

/// The chip's words for an origin.
pub fn origin_label(origin: &Origin) -> String {
    match origin {
        Origin::Repo { repo } => copy::origin::repo(repo),
        Origin::Aur => copy::origin::AUR.to_owned(),
        Origin::Flathub { .. } => copy::origin::FLATHUB.to_owned(),
    }
}

/// The chip's tone for an origin: the AUR stands out, the rest are plain.
pub fn origin_tone(origin: &Origin) -> Tone {
    match origin {
        Origin::Aur => Tone::Warn,
        Origin::Repo { .. } | Origin::Flathub { .. } => Tone::Plain,
    }
}

/// The chips of a hit: one per origin, then «Instalada».
pub fn hit_chips(hit: &Hit) -> Vec<(String, Tone)> {
    let mut items: Vec<(String, Tone)> = hit
        .origins
        .iter()
        .map(|origin| (origin_label(origin), origin_tone(origin)))
        .collect();
    // Two sources of one kind (two Flatpak remotes' builds) say it once.
    let mut seen = Vec::new();
    items.retain(|item| {
        let new = !seen.contains(&item.0);
        seen.push(item.0.clone());
        new
    });
    if hit.installed {
        items.push((copy::chip::INSTALLED.to_owned(), Tone::Good));
    }
    items
}

/// The key of the row `index` of the list `prefix`.
pub fn row_key(prefix: &'static str, index: usize) -> Key {
    Key::indexed(prefix, index as u64)
}

/// The row of `hit` `width` wide, keyed by `prefix` and `index`. A click on it opens the card;
/// `focusable` is false inside a virtual list, which is the one tab stop of its rows.
pub fn hit_row(
    prefix: &'static str,
    index: usize,
    hit: &Hit,
    width: f32,
    focusable: bool,
    cx: &ViewCx<'_>,
) -> View {
    let seed = id_of(&format!("{prefix}{index}"));
    let glyph = if hit.has_card {
        "app-window"
    } else {
        "package"
    };
    let summary = if hit.summary.is_empty() {
        copy::search::PACKAGE_FALLBACK
    } else {
        &hit.summary
    };
    let mut trailing = Vec::new();
    if width >= CHIPS_FROM {
        trailing.push(chips("malaquita-row-chips", seed, &hit_chips(hit), cx));
    }
    trailing.push(
        view::icon(
            Key::indexed("malaquita-row-go", seed),
            "chevron-right",
            icon::SM,
        )
        .tint(Role::TextFaint),
    );
    let spec = RowSpec {
        lead: Lead::View(tile(
            Key::indexed("malaquita-row-tile", seed),
            hit.icon.as_ref(),
            glyph,
            size::GLYPH_TILE,
        )),
        title: &hit.name,
        detail: Some(summary),
        detail_cut: Cut::End,
        selected: false,
        enabled: true,
        trailing,
    };
    let mut node = row(row_key(prefix, index), spec, cx)
        .width(width)
        // The virtual list counts on rows of one height.
        .height(cx.theme.metrics.large_row)
        .label(hit.name.clone());
    node.focusable = focusable;
    node
}
