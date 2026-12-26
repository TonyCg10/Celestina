//! The pieces both Antivirus tabs are built of: two-line rows that wrap, their cards, section
//! labels, capsule buttons and chips, each with the height it takes.

use celestina_app::{
    controls::{button, button_with_icon, ButtonKind},
    View, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{icon, spacing};
use celestina_ui::{view, Key, Plate};
use taffy::{AlignItems, JustifyContent, LengthPercentage};

use crate::widgets::{
    chip, chip_width, hint, label, note_height, plate, style, visible, GLYPH_SHARE, LABEL_HEIGHT,
    TALL_ROW,
};

/// A block of the scrolling column and the height it takes.
pub(super) type Block = (View, f32);

pub(super) fn key(name: &str, n: u64) -> Key {
    Key::indexed(&format!("barita-av-{name}"), n)
}

/// How tall `text` of `size` is when it wraps in `room` px.
pub(super) fn text_height(text: &str, size: f32, room: f32) -> f32 {
    (text.chars().count() as f32 * size * GLYPH_SHARE / room)
        .ceil()
        .max(1.0)
        * size
        * 1.45
}

/// What a row says and what trails it.
pub(super) struct Entry<'a> {
    pub name: String,
    pub icon: &'static str,
    pub tone: Role,
    pub title: &'a str,
    pub sub: String,
    /// The views at its end with their widths.
    pub trailing: Vec<(View, f32)>,
    pub indent: f32,
    /// The key of a row that can be picked, and whether it is the picked one.
    pub pick: Option<(Key, bool)>,
}

impl<'a> Entry<'a> {
    pub fn new(name: String, icon: &'static str, title: &'a str, sub: String) -> Entry<'a> {
        Entry {
            name,
            icon,
            tone: Role::TextLo,
            title,
            sub,
            trailing: Vec::new(),
            indent: 0.0,
            pick: None,
        }
    }

    /// The row in a card `width` wide: the second line wraps, never cut.
    pub fn build(self, width: f32, cx: &ViewCx<'_>) -> Block {
        let theme = cx.theme;
        let (title, sub) = (visible(self.title), visible(&self.sub));
        let inner = width - 2.0 * spacing::CARD_INSET;
        let trail: f32 = self.trailing.iter().map(|(_, w)| w + spacing::SM).sum();
        let room = (inner - self.indent - icon::MD - 3.0 * spacing::MD - trail).max(80.0);
        let first = theme.type_scale.row_title;
        let second = theme.type_scale.row_secondary;
        let title_height = text_height(&title, first, room);
        let sub_height = text_height(&sub, second, room);
        let height = (title_height + sub_height + 2.0 * spacing::SM).max(TALL_ROW);
        let k = |n: u64| key(&self.name, n);
        let mut labels = view::col(k(1))
            .width(room)
            .child(
                view::text(
                    k(2),
                    &title,
                    style(first, Weight::Regular, false, Role::TextHi),
                )
                .max_width(room),
            )
            .child(
                view::text(
                    k(3),
                    &sub,
                    style(second, Weight::Regular, false, Role::TextLo),
                )
                .max_width(room),
            );
        labels.style.justify_content = JustifyContent::CENTER;
        let spacer = view::row(k(5)).grow();
        let row_key = self.pick.map_or_else(|| k(0), |(key, _)| key);
        let mut row = view::row(row_key)
            .width(inner)
            .height(height)
            .gap(spacing::MD)
            .child(view::icon(k(4), self.icon, icon::MD).tint(self.tone))
            .child(labels)
            .child(spacer)
            .children(
                self.trailing
                    .into_iter()
                    .map(|(view, _)| view)
                    .collect::<Vec<_>>(),
            );
        row.style.align_items = AlignItems::CENTER;
        row.style.padding.left = LengthPercentage::length(spacing::MD + self.indent);
        row.style.padding.right = LengthPercentage::length(spacing::MD);
        if let Some((_, picked)) = self.pick {
            row = row
                .radius(theme.radius_md)
                .plate(Plate::Row)
                .interactive()
                .focusable();
            if picked {
                row = row.fill(Role::SurfaceSelected);
            }
        }
        (row, height)
    }
}

pub(super) fn card_of(name: &str, rows: Vec<Block>, width: f32, cx: &ViewCx<'_>) -> Block {
    let height = rows.iter().map(|(_, h)| h).sum::<f32>() + 2.0 * spacing::CARD_INSET;
    let rows = rows.into_iter().map(|(view, _)| view).collect();
    (plate(key(name, 0), rows, width, cx), height)
}

/// A label over a card; `count` follows the label and `action` sits at its end.
pub(super) fn section(
    name: &str,
    title: &str,
    count: Option<View>,
    action: Option<View>,
    card: Block,
    width: f32,
    cx: &ViewCx<'_>,
) -> Block {
    let head_height = if action.is_some() {
        cx.theme.control.capsule_height
    } else {
        LABEL_HEIGHT
    };
    let mut head = view::row(key(name, 1))
        .width(width)
        .height(head_height)
        .gap(spacing::SM)
        .child(label(key(name, 2), title, cx))
        .children(count)
        .child(view::row(key(name, 3)).grow());
    head.style.align_items = AlignItems::CENTER;
    if let Some(action) = action {
        head = head.child(action);
    }
    let view = view::col(key(name, 4))
        .width(width)
        .child(head)
        .child(card.0);
    (view, head_height + card.1)
}

/// The width a capsule button with `text` takes.
fn button_width(text: &str, glyph: bool, cx: &ViewCx<'_>) -> f32 {
    let glyph = if glyph { 16.0 + spacing::SM } else { 0.0 };
    text.chars().count() as f32 * cx.theme.control.button_text * GLYPH_SHARE
        + 2.0 * cx.theme.control.button_padding
        + glyph
}

pub(super) fn action(key: Key, text: &str, enabled: bool, cx: &ViewCx<'_>) -> (View, f32) {
    (
        button(key, text, ButtonKind::Normal, enabled, cx),
        button_width(text, false, cx),
    )
}

pub(super) fn action_with(
    key: Key,
    glyph: &'static str,
    text: &str,
    enabled: bool,
    cx: &ViewCx<'_>,
) -> (View, f32) {
    (
        button_with_icon(key, glyph, text, ButtonKind::Normal, enabled, cx),
        button_width(text, true, cx),
    )
}

pub(super) fn pill(name: &str, text: &str, role: Role, cx: &ViewCx<'_>) -> (View, f32) {
    (
        chip(key(name, 8), key(name, 9), text, role, cx.theme),
        chip_width(text, cx.theme),
    )
}

pub(super) fn note(
    name: &str,
    glyph: &'static str,
    text: &str,
    width: f32,
    cx: &ViewCx<'_>,
) -> Block {
    (
        hint(key(name, 0), glyph, text, width, cx.theme),
        note_height(text, width, cx.theme),
    )
}

/// A column of lines that wrap, with a button at its end: the card of one file.
pub(super) fn facts(
    name: &str,
    lines: &[(String, Weight, Role)],
    button: Option<(View, f32)>,
    width: f32,
    cx: &ViewCx<'_>,
) -> Block {
    let inner = width - 2.0 * spacing::CARD_INSET;
    let trail = button.as_ref().map_or(0.0, |(_, w)| w + spacing::MD);
    let room = (inner - 2.0 * spacing::MD - trail).max(80.0);
    let size = cx.theme.type_scale.row_secondary;
    let mut column = view::col(key(name, 1)).width(room).gap(spacing::XS);
    let mut height = 2.0 * spacing::SM;
    for (index, (text, weight, role)) in lines.iter().enumerate() {
        let text = visible(text);
        height += text_height(&text, size, room) + spacing::XS;
        column = column.child(
            view::text(
                key(&format!("{name}-line"), index as u64),
                &text,
                style(size, *weight, false, *role),
            )
            .max_width(room),
        );
    }
    let mut row = view::row(key(name, 2))
        .width(inner)
        .height(height)
        .gap(spacing::MD)
        .child(column);
    row.style.align_items = AlignItems::CENTER;
    row.style.padding.left = LengthPercentage::length(spacing::MD);
    row.style.padding.right = LengthPercentage::length(spacing::MD);
    if let Some((button, _)) = button {
        row = row.child(view::row(key(name, 3)).grow()).child(button);
    }
    card_of(&format!("{name}-card"), vec![(row, height)], width, cx)
}
