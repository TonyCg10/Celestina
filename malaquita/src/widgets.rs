//! Shared pieces of the pages: text styles, chips, hints, blank boards, the icon tile and
//! the scrolling page. Sizes are the tokens' or the approved preview's.

use std::{
    cell::Cell,
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
};

use celestina_app::{
    controls::{card, section_label},
    scroll_area, ScrollState, TickCx, UiEvent, ViewCx,
};
use celestina_paint::{IconKey, Role, TextStyle, Theme, Weight};
use celestina_tokens::generated::{icon, radius, size, spacing};
use celestina_ui::{view, Key, View, ViewKind};
use malaquita_core::catalog::Icon;
use taffy::{AlignItems, JustifyContent, LengthPercentage};

/// The height of a section label row. Token candidate: none names it.
pub const LABEL_HEIGHT: f32 = 28.0;
/// The room between two blocks of a scrolling page.
pub const BLOCK_GAP: f32 = spacing::SM;
/// A row of one line.
pub const ROW_HEIGHT: f32 = spacing::ROW_HEIGHT;
/// A row of two lines.
pub const TALL_ROW: f32 = size::ROW_HEIGHT_LG;
/// How wide a glyph is as a share of its type size, to guess where a text wraps.
const GLYPH_SHARE: f32 = 0.58;
/// The line a note takes at most.
const NOTE_LINES: f32 = 2.0;

pub fn style(size: f32, weight: Weight, tabular: bool, role: Role) -> TextStyle {
    TextStyle {
        size,
        weight,
        tabular,
        role,
    }
}

/// The room of a page beside the side list: the window less the list, the bar and the margin.
pub fn page_area(window: (f32, f32)) -> (f32, f32) {
    let width = window.0
        - celestina_app::nav::width(celestina_app::nav::mode(window.0))
        - spacing::SM
        - size::WINDOW_MARGIN;
    let height = window.1 - spacing::TOP_BAR_HEIGHT - size::WINDOW_MARGIN;
    (width.max(0.0), height.max(0.0))
}

/// A column page's measure: the content column's widest.
pub fn column_width(width: f32) -> f32 {
    width.min(celestina_tokens::generated::control::CONTENT_COLUMN_MAX)
}

/// A stable id for an item, to key its nodes.
pub fn id_of(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

fn key_seed(key: Key) -> u64 {
    id_of(&format!("{key:?}"))
}

/// The pill with a short word.
pub fn chip(key: Key, text_key: Key, text: &str, role: Role, theme: &Theme) -> View {
    let ink = style(
        theme.type_scale.caption,
        Weight::Regular,
        false,
        Role::TextHi,
    );
    let mut chip = view::row(key)
        .radius(radius::PILL)
        .fill(role)
        .child(view::text(text_key, text, ink));
    chip.style.align_items = AlignItems::CENTER;
    chip.style.padding.left = LengthPercentage::length(spacing::SM);
    chip.style.padding.right = LengthPercentage::length(spacing::SM);
    chip.style.padding.top = LengthPercentage::length(2.0);
    chip.style.padding.bottom = LengthPercentage::length(2.0);
    chip
}

/// The width a chip with `text` takes.
pub fn chip_width(text: &str, theme: &Theme) -> f32 {
    text.chars().count() as f32 * theme.type_scale.caption * GLYPH_SHARE + 2.0 * spacing::SM
}

/// A row of chips under `prefix`: `(text, role)` pairs, keyed by `id` and position.
pub fn chips(prefix: &'static str, id: u64, items: &[(String, Role)], theme: &Theme) -> View {
    let mut row = view::row(Key::indexed(prefix, id.wrapping_mul(64))).gap(spacing::XS);
    row.style.align_items = AlignItems::CENTER;
    for (at, (text, role)) in items.iter().enumerate() {
        let base = id.wrapping_mul(64).wrapping_add(1 + 2 * at as u64);
        row = row.child(chip(
            Key::indexed(prefix, base),
            Key::indexed(prefix, base + 1),
            text,
            *role,
            theme,
        ));
    }
    row
}

/// How tall a wrapped note of `text` is in `width` px.
pub fn note_height(text: &str, width: f32, theme: &Theme) -> f32 {
    let line = theme.type_scale.caption * 1.45;
    let room = (width - icon::SM - spacing::SM).max(1.0);
    let chars = text.chars().count() as f32 * theme.type_scale.caption * GLYPH_SHARE;
    (chars / room).ceil().clamp(1.0, NOTE_LINES + 1.0) * line
}

/// A note with its icon, wrapped in `width`: the preview's `.hint`.
pub fn hint(key: Key, icon_name: &'static str, text: &str, width: f32, theme: &Theme) -> View {
    let room = (width - icon::SM - spacing::SM).max(1.0);
    let mut row = view::row(key)
        .width(width)
        .height(note_height(text, width, theme))
        .gap(spacing::SM)
        .child(
            view::icon(
                Key::indexed("malaquita-hint-icon", key_seed(key)),
                icon_name,
                icon::SM,
            )
            .tint(Role::TextFaint),
        )
        .child(
            view::text(
                Key::indexed("malaquita-hint-text", key_seed(key)),
                text,
                style(
                    theme.type_scale.caption,
                    Weight::Regular,
                    false,
                    Role::TextLo,
                ),
            )
            .max_width(room),
        );
    row.style.align_items = AlignItems::FLEX_START;
    row.style.padding.left = LengthPercentage::length(spacing::LG);
    row
}

/// A section label with its room reserved.
pub fn label(key: Key, text: &str, cx: &ViewCx<'_>) -> View {
    section_label(key, text, cx).height(LABEL_HEIGHT)
}

/// A card of `rows` rows of `row_height`: what it takes in a scrolling page.
pub fn card_height(rows: usize, row_height: f32) -> f32 {
    rows as f32 * row_height + 2.0 * spacing::CARD_INSET
}

/// A card `width` wide around `rows`.
pub fn plate(key: Key, rows: Vec<View>, width: f32, cx: &ViewCx<'_>) -> View {
    card(key, rows, cx).width(width)
}

/// The tile of an application or package: its catalog icon over a plate, or `glyph`.
pub fn tile(key: Key, icon: Option<&Icon>, glyph: &'static str, side: f32) -> View {
    let inner = side * 0.64;
    let mut art = view::icon(
        Key::indexed("malaquita-tile-icon", key_seed(key)),
        glyph,
        inner,
    )
    .tint(Role::TextHi);
    if let ViewKind::Icon { key: icon_key, .. } = &mut art.kind {
        match icon {
            Some(Icon::Stock(name)) => *icon_key = IconKey::Theme(name.clone()),
            Some(Icon::File(path)) => *icon_key = IconKey::File(path.clone()),
            // A remote icon is fetched by a later chunk; the glyph stands in.
            Some(Icon::Remote(_)) | None => {}
        }
    }
    let mut tile = view::row(key)
        .size(side, side)
        .radius(side / 4.0)
        .fill(Role::ControlFill)
        .child(art);
    tile.style.align_items = AlignItems::CENTER;
    tile.style.justify_content = JustifyContent::CENTER;
    tile
}

/// A board that says one thing: an emblem, a title, a text and what follows (the preview's `.blank`).
pub fn blank(
    prefix: &'static str,
    emblem: &'static str,
    title: &str,
    text: &str,
    extras: Vec<View>,
    area: (f32, f32),
    theme: &Theme,
) -> View {
    let k = |n: u64| Key::indexed(prefix, n);
    let mut emblem_box = view::row(k(1))
        .size(size::GLYPH_TILE_LG, size::GLYPH_TILE_LG)
        .radius(theme.radius_lg)
        .fill(Role::ControlFill)
        .child(view::icon(k(2), emblem, icon::LG).tint(Role::TextLo));
    emblem_box.style.align_items = AlignItems::CENTER;
    emblem_box.style.justify_content = JustifyContent::CENTER;
    let room = (area.0 - 2.0 * spacing::XXL).clamp(120.0, 440.0);
    let mut col = view::col(k(3))
        .width(room)
        .gap(spacing::MD)
        .child(emblem_box)
        .child(
            view::text(
                k(4),
                title,
                style(
                    theme.type_scale.title,
                    Weight::Semibold,
                    false,
                    Role::TextHi,
                ),
            )
            .max_width(room),
        )
        .child(
            view::text(
                k(5),
                text,
                style(theme.type_scale.body, Weight::Regular, false, Role::TextLo),
            )
            .max_width(room),
        )
        .children(extras);
    col.style.align_items = AlignItems::CENTER;
    let mut page = view::col(k(6)).size(area.0, area.1).child(col);
    page.style.align_items = AlignItems::CENTER;
    page.style.justify_content = JustifyContent::CENTER;
    page
}

/// A column of blocks with the room between them, and the height it adds up to: what a
/// scrolling page tells its scroller.
pub struct Stack {
    view: View,
    total: f32,
    any: bool,
}

impl Stack {
    pub fn new(key: Key, width: f32) -> Stack {
        Stack {
            view: view::col(key).width(width).gap(BLOCK_GAP),
            total: 0.0,
            any: false,
        }
    }

    /// Adds `child`, which takes `height`.
    pub fn push(&mut self, child: View, height: f32) {
        if self.any {
            self.total += BLOCK_GAP;
        }
        self.any = true;
        self.total += height;
        self.view = std::mem::replace(&mut self.view, view::col(Key::STALE)).child(child);
    }

    /// The column and its height, with a margin at the end.
    pub fn finish(self) -> (View, f32) {
        (self.view, self.total + spacing::LG)
    }
}

/// A page that scrolls: its state, and the sizes the last frame saw.
#[derive(Debug, Default)]
pub struct Scroller {
    state: ScrollState,
    content: Cell<f32>,
    viewport: Cell<f32>,
}

impl Scroller {
    /// `content` in a scroll area `viewport` tall.
    pub fn view(&self, key: Key, content: View, content_height: f32, viewport: f32) -> View {
        self.content.set(content_height);
        self.viewport.set(viewport);
        scroll_area(key, &self.state, viewport, content)
    }

    /// The wheel; true when it was the page's.
    pub fn event(&mut self, ev: &UiEvent) -> bool {
        if let UiEvent::Scroll(_, _, dy) = ev {
            self.state
                .set_extent(self.content.get(), self.viewport.get());
            self.state.wheel(*dy);
            return true;
        }
        false
    }

    pub fn tick(&mut self, key: Key, cx: &mut TickCx<'_>) {
        self.state.follow(key, cx);
    }

    /// Back to the top, for a page that shows something else.
    pub fn reset(&mut self) {
        self.state = ScrollState::new();
    }
}

/// The note a blocked helper puts above a page: why the privileged buttons are off and the
/// command that fixes it. `None` when the helper is ready.
pub fn helper_hint(
    state: &malaquita_core::install::HelperState,
    width: f32,
    theme: &Theme,
) -> Option<(View, f32)> {
    let text = crate::copy::helper::note(state)?;
    let height = note_height(&text, width, theme);
    Some((
        hint(
            Key::named("malaquita-helper-note"),
            "circle-alert",
            &text,
            width,
            theme,
        ),
        height,
    ))
}
