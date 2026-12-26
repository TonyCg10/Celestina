//! The row of a result list: the tile, the name and summary, the chips of the origins and
//! the state. Explorar's news and the search results share it.

use celestina_app::{table::cut_to_width, ViewCx};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{icon, size, spacing};
use celestina_ui::{view, Key, Plate, View};
use malaquita_core::search::{Hit, Origin};
use taffy::{AlignItems, LengthPercentage};

use crate::{
    copy,
    widgets::{chip_width, chips, id_of, style, tile, TALL_ROW},
};

/// The chip's words for an origin.
pub fn origin_label(origin: &Origin) -> String {
    match origin {
        Origin::Repo { repo } => copy::origin::repo(repo),
        Origin::Aur => copy::origin::AUR.to_owned(),
        Origin::Flathub { .. } => copy::origin::FLATHUB.to_owned(),
    }
}

/// The chip's ink for an origin: the AUR stands out, the rest are plain.
pub fn origin_role(origin: &Origin) -> Role {
    match origin {
        Origin::Aur => Role::Warning,
        Origin::Repo { .. } | Origin::Flathub { .. } => Role::ControlFill,
    }
}

/// The chips of a hit: one per origin, then «Instalada».
pub fn hit_chips(hit: &Hit) -> Vec<(String, Role)> {
    let mut items: Vec<(String, Role)> = hit
        .origins
        .iter()
        .map(|origin| (origin_label(origin), origin_role(origin)))
        .collect();
    if hit.installed {
        items.push((copy::chip::INSTALLED.to_owned(), Role::Success));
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
    let theme = cx.theme;
    let key = row_key(prefix, index);
    let seed = id_of(&format!("{prefix}{index}"));
    let items = hit_chips(hit);
    let chip_room: f32 = items
        .iter()
        .map(|(text, _)| chip_width(text, theme) + spacing::XS)
        .sum();
    let side = size::GLYPH_TILE;
    let room = (width - 2.0 * spacing::SM - 2.0 * spacing::MD - side - icon::SM).max(0.0);
    // Narrow rows keep the words and drop the chips.
    let show_chips = chip_room < room * 0.6;
    let text_room = (room - if show_chips { chip_room } else { 0.0 }).max(0.0);
    let first = style(
        theme.type_scale.row_title,
        Weight::Regular,
        false,
        Role::TextHi,
    );
    let second = style(
        theme.type_scale.row_secondary,
        Weight::Regular,
        false,
        Role::TextLo,
    );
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
    let text = view::col(Key::indexed("malaquita-row-text", seed))
        .width(text_room)
        .clip()
        .child(view::text(
            Key::indexed("malaquita-row-name", seed),
            &cut_to_width(&hit.name, first.size, text_room),
            first,
        ))
        .child(view::text(
            Key::indexed("malaquita-row-summary", seed),
            &cut_to_width(summary, second.size, text_room),
            second,
        ));
    let mut spacer = view::row(Key::indexed("malaquita-row-spacer", seed)).grow();
    spacer.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
    let mut row = view::row(key)
        .width(width)
        .height(TALL_ROW)
        .radius(theme.radius_md)
        .gap(spacing::MD)
        .clip()
        .plate(Plate::Row)
        .interactive()
        .label(hit.name.clone())
        .child(tile(
            Key::indexed("malaquita-row-tile", seed),
            hit.icon.as_ref(),
            glyph,
            side,
        ))
        .child(text)
        .child(spacer);
    if focusable {
        row = row.focusable();
    }
    if show_chips {
        row = row.child(chips("malaquita-row-chips", seed, &items, theme));
    }
    row = row.child(
        view::icon(
            Key::indexed("malaquita-row-go", seed),
            "chevron-right",
            icon::SM,
        )
        .tint(Role::TextFaint),
    );
    row.style.align_items = AlignItems::CENTER;
    row.style.padding.left = LengthPercentage::length(spacing::SM);
    row.style.padding.right = LengthPercentage::length(spacing::SM);
    row
}
