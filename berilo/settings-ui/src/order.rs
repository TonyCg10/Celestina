//! The order sheet: what the icon column's bar and column hold, moved up and down.

use berilo_settings::{Choice, Settings};
use celestina_app::{
    controls::{icon_button, Label},
    Key, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, View};

use crate::view::style;

/// The names of what can be moved, in the enums' order, and of the two lists.
#[derive(Debug)]
pub struct OrderWords {
    pub bar_title: &'static str,
    pub column_title: &'static str,
    pub bar: &'static [&'static str],
    pub column: &'static [&'static str],
    pub up: &'static str,
    pub down: &'static str,
}

/// The two lists of the sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum List {
    Bar,
    Column,
}

/// Keyed by what is moved, not by where it is: the focus goes with it.
pub fn k_move(list: List, word: &str, up: bool) -> Key {
    let name = match (list, up) {
        (List::Bar, true) => "settings-order-bar-up",
        (List::Bar, false) => "settings-order-bar-down",
        (List::Column, true) => "settings-order-column-up",
        (List::Column, false) => "settings-order-column-down",
    };
    Key::named(&format!("{name}-{word}"))
}

fn moved<C: Choice + PartialEq>(order: &mut [C], list: List, key: Key) -> bool {
    let found = order.iter().enumerate().find_map(|(i, item)| {
        [true, false]
            .into_iter()
            .find(|up| k_move(list, item.word(), *up) == key)
            .map(|up| (i, up))
    });
    let Some((from, up)) = found else {
        return false;
    };
    let to = if up {
        from.checked_sub(1)
    } else {
        Some(from + 1).filter(|to| *to < order.len())
    };
    if let Some(to) = to {
        order.swap(from, to);
    }
    true
}

/// The settings after the move `key` asks, unchanged at an end; `None` when
/// the key is not a move button's.
pub fn click(key: Key, settings: &Settings) -> Option<Settings> {
    let mut next = settings.clone();
    (moved(&mut next.bar_order, List::Bar, key) || moved(&mut next.column_order, List::Column, key))
        .then_some(next)
}

fn rows<C: Choice>(
    list: List,
    order: &[C],
    names: &[&str],
    words: &OrderWords,
    cx: &ViewCx<'_>,
) -> Vec<View> {
    let last = order.len().saturating_sub(1);
    order
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let name = C::ALL
                .iter()
                .position(|c| c.word() == item.word())
                .and_then(|at| names.get(at))
                .map_or(item.word(), |name| name);
            let button = |up: bool, on: bool| {
                let (icon, what) = if up {
                    ("chevron-up", words.up)
                } else {
                    ("chevron-down", words.down)
                };
                let label = Label::owned(format!("{what}: {name}"));
                let mut node = icon_button(k_move(list, item.word(), up), icon, label, on, cx);
                // At an end it only looks off: a button that left the focus
                // order would drop the focus of whoever just moved there.
                node.hover_only = false;
                node.interactive().focusable()
            };
            let mut line = view::row(Key::named(item.word()))
                .gap(cx.theme.spacing.sm)
                .child(
                    view::text(
                        Key::named("settings-order-name"),
                        name,
                        style(cx.theme.type_scale.body, Weight::Regular, Role::TextHi),
                    )
                    .grow(),
                )
                .child(button(true, i > 0))
                .child(button(false, i < last));
            line.style.align_items = taffy::AlignItems::CENTER;
            line
        })
        .collect()
}

/// Both lists, each under its title.
pub fn view(settings: &Settings, words: &OrderWords, cx: &ViewCx<'_>) -> View {
    let title = |key: &'static str, text: &str| {
        view::text(
            Key::named(key),
            text,
            style(cx.theme.type_scale.caption, Weight::Semibold, Role::TextLo),
        )
    };
    view::col(Key::named("settings-order"))
        .gap(cx.theme.spacing.xs)
        .child(title("settings-order-bar", words.bar_title))
        .children(rows(List::Bar, &settings.bar_order, words.bar, words, cx))
        .child(title("settings-order-column", words.column_title))
        .children(rows(
            List::Column,
            &settings.column_order,
            words.column,
            words,
            cx,
        ))
}
