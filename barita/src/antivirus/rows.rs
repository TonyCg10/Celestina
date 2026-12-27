//! The pieces both Antivirus tabs are built of: two-line rows that wrap, their cards, section
//! labels, capsule buttons and chips.

use celestina_app::{
    controls::{button, button_with_icon, ButtonKind},
    View, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::icon;
use celestina_ui::{view, Key, Plate};
use taffy::{AlignItems, JustifyContent, LengthPercentage, LengthPercentageAuto};

use crate::widgets::{chosen, label, plate, style, tag, visible};

pub(super) fn key(name: &str, n: u64) -> Key {
    Key::indexed(&format!("barita-av-{name}"), n)
}

/// What a row says and what trails it.
pub(super) struct Entry<'a> {
    pub name: String,
    pub icon: &'static str,
    pub tone: Role,
    pub title: &'a str,
    pub sub: String,
    /// The views at its end.
    pub trailing: Vec<View>,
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
    pub fn build(self, width: f32, cx: &ViewCx<'_>) -> View {
        let theme = cx.theme;
        let (title, sub) = (visible(self.title), visible(&self.sub));
        let inner = width - 2.0 * theme.metrics.plate_padding;
        let k = |n: u64| key(&self.name, n);
        let mut labels = view::col(k(1))
            .grow()
            .min_width(0.0)
            .child(
                view::text(
                    k(2),
                    &title,
                    style(
                        theme.type_scale.row_title,
                        Weight::Regular,
                        false,
                        Role::TextHi,
                    ),
                )
                .wrap(),
            )
            .child(
                view::text(
                    k(3),
                    &sub,
                    style(
                        theme.type_scale.row_secondary,
                        Weight::Regular,
                        false,
                        Role::TextLo,
                    ),
                )
                .wrap(),
            );
        labels.style.justify_content = JustifyContent::CENTER;
        let row_key = self.pick.map_or_else(|| k(0), |(key, _)| key);
        let mut row = view::row(row_key)
            .width(inner)
            .gap(theme.spacing.md)
            .padding_xy(theme.spacing.md, theme.spacing.sm)
            .child(view::icon(k(4), self.icon, icon::MD).tint(self.tone))
            .child(labels)
            .children(self.trailing.into_iter().map(|view| view.shrink(0.0)));
        row.style.min_size.height = LengthPercentageAuto::length(theme.metrics.large_row);
        row.style.align_items = AlignItems::CENTER;
        row.style.padding.left = LengthPercentage::length(theme.spacing.md + self.indent);
        if let Some((_, picked)) = self.pick {
            row = row
                .radius(theme.radius_md)
                .plate(Plate::Row)
                .interactive()
                .focusable();
            row = chosen(row, picked, theme);
        }
        row
    }
}

pub(super) fn card_of(name: &str, rows: Vec<View>, width: f32, cx: &ViewCx<'_>) -> View {
    plate(key(name, 0), rows, width, cx)
}

/// A label over a card; `count` follows the label and `action` sits at its end.
pub(super) fn section(
    name: &str,
    title: &str,
    count: Option<View>,
    action: Option<View>,
    card: View,
    width: f32,
    cx: &ViewCx<'_>,
) -> View {
    let mut head = view::row(key(name, 1))
        .width(width)
        .gap(cx.theme.spacing.sm)
        .child(label(key(name, 2), title, cx))
        .children(count)
        .child(view::row(key(name, 3)).grow());
    head.style.align_items = AlignItems::CENTER;
    if let Some(action) = action {
        // The action must not push into the card: keep the label's gap under it.
        let gap = celestina_tokens::generated::control::SECTION_LABEL_GAP_BELOW;
        let tall = cx
            .theme
            .metrics
            .control
            .max(cx.theme.control.capsule_height);
        head = head.child(action).height(tall + gap);
        head.style.padding.bottom = taffy::LengthPercentage::length(gap);
    }
    view::col(key(name, 4)).width(width).child(head).child(card)
}

/// A [`section`] with its weight for `page::cards`: its card's rows and the label.
pub(super) fn weighed(section: View) -> (View, usize) {
    let rows = section
        .children
        .get(1)
        .map_or(1, |card| card.children.len());
    (section, rows + 1)
}

pub(super) fn action(key: Key, text: &str, enabled: bool, cx: &ViewCx<'_>) -> View {
    button(key, text, ButtonKind::Normal, enabled, cx)
}

pub(super) fn action_with(
    key: Key,
    glyph: &'static str,
    text: &str,
    enabled: bool,
    cx: &ViewCx<'_>,
) -> View {
    button_with_icon(key, glyph, text, ButtonKind::Normal, enabled, cx)
}

pub(super) fn pill(name: &str, text: &str, role: Role, cx: &ViewCx<'_>) -> View {
    tag(key(name, 8), text, role, cx)
}

pub(super) fn note(
    name: &str,
    glyph: &'static str,
    text: &str,
    width: f32,
    cx: &ViewCx<'_>,
) -> View {
    crate::widgets::note(key(name, 0), glyph, text, cx).width(width)
}

/// A column of lines that wrap, with a button at its end: the card of one file.
pub(super) fn facts(
    name: &str,
    lines: &[(String, Weight, Role)],
    button: Option<View>,
    width: f32,
    cx: &ViewCx<'_>,
) -> View {
    let inner = width - 2.0 * cx.theme.metrics.plate_padding;
    let size = cx.theme.type_scale.row_secondary;
    let mut column = view::col(key(name, 1))
        .grow()
        .min_width(0.0)
        .gap(cx.theme.spacing.xs);
    for (index, (text, weight, role)) in lines.iter().enumerate() {
        column = column.child(
            view::text(
                key(&format!("{name}-line"), index as u64),
                &visible(text),
                style(size, *weight, false, *role),
            )
            .wrap(),
        );
    }
    let mut row = view::row(key(name, 2))
        .width(inner)
        .gap(cx.theme.spacing.md)
        .padding_xy(cx.theme.spacing.md, cx.theme.spacing.sm)
        .child(column);
    row.style.align_items = AlignItems::CENTER;
    if let Some(button) = button {
        row = row.child(button.shrink(0.0));
    }
    card_of(&format!("{name}-card"), vec![row], width, cx)
}
