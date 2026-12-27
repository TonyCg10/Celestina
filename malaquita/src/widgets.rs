//! Shared pieces of the pages: text styles, chips, notes, states, the icon tile and the
//! scrolling page. Sizes are the theme's.

use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
};

use celestina_app::{
    controls::{card, section_label},
    scroll_area, ScrollState, TickCx, UiEvent, ViewCx,
};
use celestina_app_kit::page;
use celestina_app_pieces::{self as pieces, State, Tone};
use celestina_paint::{IconKey, Role, TextStyle, Theme, Weight};
use celestina_tokens::generated::control::SECTION_GAP;
use celestina_ui::{view, Align, Justify, Key, View, ViewKind};
use malaquita_core::catalog::Icon;
use taffy::LengthPercentage;

/// The height of a section label row. Token candidate: none names it.
pub const LABEL_HEIGHT: f32 = 28.0;

pub fn style(size: f32, weight: Weight, tabular: bool, role: Role) -> TextStyle {
    TextStyle {
        size,
        weight,
        tabular,
        role,
    }
}

/// The room of a page beside the side list, as the page frame leaves it: the kit's content
/// width, under the title band.
pub fn page_area(theme: &Theme, window: (f32, f32)) -> (f32, f32) {
    let height = window.1 - theme.metrics.title_band - theme.metrics.window_margin;
    (page::content_width(theme, window.0), height.max(0.0))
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

/// A row of chips under `prefix`: `(text, tone)` pairs, keyed by `id` and position.
pub fn chips(prefix: &'static str, id: u64, items: &[(String, Tone)], cx: &ViewCx<'_>) -> View {
    let mut row = view::row(Key::indexed(prefix, id.wrapping_mul(64)))
        .gap(cx.theme.spacing.xs)
        .align(Align::Center)
        .wrap_items();
    for (at, (text, tone)) in items.iter().enumerate() {
        let key = Key::indexed(prefix, id.wrapping_mul(64).wrapping_add(1 + at as u64));
        row = row.child(pieces::chip(key, text, *tone, cx));
    }
    row
}

/// A note with its icon, wrapped in `width`, in from the plate's edge.
pub fn note(key: Key, icon_name: &'static str, text: &str, width: f32, cx: &ViewCx<'_>) -> View {
    let mut note = pieces::hint(key, icon_name, text, cx).width(width);
    note.style.padding.left = LengthPercentage::length(cx.theme.spacing.lg);
    note
}

/// A section label with its room reserved.
pub fn label(key: Key, text: &str, cx: &ViewCx<'_>) -> View {
    section_label(key, text, cx).height(LABEL_HEIGHT)
}

/// `body` under its section label, as one block of a [`column`].
pub fn labelled(key: Key, text: &str, body: View, cx: &ViewCx<'_>) -> View {
    view::col(key)
        .gap(cx.theme.spacing.xs)
        .child(label(
            Key::indexed("malaquita-labelled", id_of(text)),
            text,
            cx,
        ))
        .child(body)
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
    view::row(key)
        .size(side, side)
        .shrink(0.0)
        .radius(side / 4.0)
        .fill(Role::ControlFill)
        .align(Align::Center)
        .justify(Justify::Center)
        .child(art)
}

/// A page or block with nothing to list: loading (`busy`), empty or failed.
/// A label and its value on one card line.
pub fn fact(at: u64, name: &str, value: &str, width: f32, cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let title = style(
        theme.type_scale.row_secondary,
        Weight::Semibold,
        false,
        Role::TextHi,
    );
    let body = style(
        theme.type_scale.row_secondary,
        Weight::Regular,
        false,
        Role::TextLo,
    );
    let mut col = view::col(Key::indexed("malaquita-fact", at))
        .width(width)
        .padding_xy(0.0, theme.spacing.xs);
    if !name.is_empty() {
        col = col.child(view::text(
            Key::indexed("malaquita-fact-name", at),
            name,
            title,
        ));
    }
    col.child(view::text(Key::indexed("malaquita-fact-value", at), value, body).wrap())
}

pub fn blank(
    prefix: &'static str,
    icon: &'static str,
    busy: bool,
    phrase: &str,
    explanation: &str,
    action: Option<View>,
    cx: &ViewCx<'_>,
) -> View {
    let spec = State {
        icon,
        busy,
        phrase,
        explanation: Some(explanation),
        action,
    };
    pieces::state(prefix, spec, cx)
}

/// The column of a page of stacked blocks: `SECTION_GAP` between them, a margin at the end.
pub fn column(key: Key, width: f32, theme: &Theme) -> View {
    view::col(key)
        .width(width)
        .gap(SECTION_GAP)
        .padding_sides(0.0, 0.0, theme.spacing.lg)
}

/// The column of a page of bare lines (notes, buttons, filters) around cards: `spacing.sm`
/// between them. Stack cards with [`page::stack`] so they keep `SECTION_GAP`.
pub fn flat_column(key: Key, width: f32, theme: &Theme) -> View {
    view::col(key)
        .width(width)
        .gap(theme.spacing.sm)
        .padding_sides(0.0, 0.0, theme.spacing.lg)
}

/// A page that scrolls.
#[derive(Debug, Default)]
pub struct Scroller {
    state: ScrollState,
}

impl Scroller {
    /// `content` in a scroll area `viewport` tall.
    pub fn view(&self, key: Key, content: View, viewport: f32) -> View {
        scroll_area(key, &self.state, viewport, content)
    }

    /// The wheel; true when it was the page's.
    pub fn event(&mut self, ev: &UiEvent) -> bool {
        if let UiEvent::Scroll(_, _, dy) = ev {
            self.state.wheel(*dy);
            return true;
        }
        false
    }

    /// Takes the content's height from the last layout and glides.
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
    cx: &ViewCx<'_>,
) -> Option<View> {
    let text = crate::copy::helper::note(state)?;
    Some(note(
        Key::named("malaquita-helper-note"),
        "circle-alert",
        &text,
        width,
        cx,
    ))
}
