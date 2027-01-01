//! The app picker (`Una app` > `Elegir en el PC`): the phone's launchable
//! apps as tiles with an initial on a tint of the package, a filter and the
//! dialog's view (board `Espejo-botones`).

use celestina_app::{
    controls::{button, spinner, text_field, ButtonKind},
    View, ViewCx,
};
use celestina_app_pieces::tile_selected;
use celestina_paint::Theme;
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{border, control, icon};
use celestina_ui::{view, FieldId, Key, ListKey};
use std::cell::Cell;

use taffy::{AlignItems, JustifyContent};

use super::{app_icons::Icons, keys};
use crate::{
    copy,
    look::{centred, full, style},
};

/// The field of the picker's filter.
pub const SEARCH_FIELD: FieldId = FieldId(0x7002);
/// Rows the dialog shows at once in a window tall enough; the wheel and the arrow keys move the rest
/// into view (a scroll area needs a frame tick this page does not get).
pub const VISIBLE_ROWS: usize = 3;
/// A tile's least width and its height. Token candidates: no token names
/// them. The row's tiles share the width the dialog has, so they are never
/// narrower than this and no gap is left on the right.
const MIN_TILE_WIDTH: f32 = 92.0;
const TILE_HEIGHT: f32 = 84.0;
/// The coloured square with the initial.
const GLYPH: f32 = 40.0;
/// The wheel's travel that moves the grid one row.
const WHEEL_ROW: f32 = 30.0;
/// The tints a package's hash picks from.
const TINTS: [Role; 6] = [
    Role::GlyphAccentBlue,
    Role::GlyphAccentViolet,
    Role::GlyphAccentCyan,
    Role::GlyphAccentGreen,
    Role::GlyphAccentAmber,
    Role::GlyphAccentCoral,
];

/// The width the dialog's content has in a window `window` px wide: the
/// card is the dialog token wide, or the window less its margins when that
/// is narrower, less its padding.
pub fn content_width(theme: &Theme, window: f32) -> f32 {
    let pad = theme.spacing.lg;
    let card = control::DIALOG_WIDTH.min((window - 2.0 * pad).max(0.0));
    (card - 2.0 * pad).max(0.0)
}

/// Tiles per row in a content `width` px wide, `gap` apart: as many as keep
/// each at its least width, one at the least.
pub fn columns(width: f32, gap: f32) -> usize {
    (((width + gap) / (MIN_TILE_WIDTH + gap)).floor() as usize).max(1)
}

/// A tile's width when `columns` of them share `width` px.
fn tile_width(width: f32, columns: usize, gap: f32) -> f32 {
    (width - gap * (columns.saturating_sub(1)) as f32) / columns as f32
}

/// Grid rows a window `height` px tall has room for beside the dialog's
/// title, filter, buttons and insets.
fn rows_for(theme: &Theme, height: f32) -> usize {
    let space = theme.spacing;
    let metrics = theme.metrics;
    let chrome = theme.type_scale.title * 1.5
        + metrics.field
        + metrics.button
        + 3.0 * space.md
        + 4.0 * space.lg;
    let grid = |rows: usize| rows as f32 * TILE_HEIGHT + (rows - 1) as f32 * space.xs;
    (2..=VISIBLE_ROWS)
        .rev()
        .find(|rows| chrome + grid(*rows) <= height)
        .unwrap_or(1)
}

/// What the dialog shows under the filter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Apps {
    /// The phone has been asked for its list.
    Loading,
    /// The list or the start failed: the line that says so.
    Failed(String),
    Ready(Vec<Entry>),
}

/// One launchable app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub label: String,
    pub package: String,
    /// The label lower-cased and without accents, for the filter.
    folded: String,
}

impl Entry {
    pub fn new(label: &str, package: &str) -> Entry {
        Entry {
            label: label.to_owned(),
            package: package.to_owned(),
            folded: fold(label),
        }
    }

    /// The tint of the app's tile: the same package, the same colour.
    pub fn tint(&self) -> Role {
        let hash = self
            .package
            .bytes()
            .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
                (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
            });
        TINTS[(hash % TINTS.len() as u64) as usize]
    }

    /// The tile's initial.
    pub fn initial(&self) -> String {
        self.label
            .chars()
            .find(|c| c.is_alphanumeric())
            .map(|c| c.to_uppercase().collect())
            .unwrap_or_default()
    }
}

/// `text` lower-cased with the Spanish accents and the tilde taken off.
pub fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            '\u{e0}' | '\u{e1}' | '\u{e2}' | '\u{e4}' => 'a',
            '\u{e8}' | '\u{e9}' | '\u{ea}' | '\u{eb}' => 'e',
            '\u{ec}' | '\u{ed}' | '\u{ee}' | '\u{ef}' => 'i',
            '\u{f2}' | '\u{f3}' | '\u{f4}' | '\u{f6}' => 'o',
            '\u{f9}' | '\u{fa}' | '\u{fb}' | '\u{fc}' => 'u',
            '\u{f1}' => 'n',
            c => c,
        })
        .collect()
}

/// The picker while it is open. `id` numbers it: a late answer for an older
/// picker is dropped.
#[derive(Clone, Debug, PartialEq)]
pub struct Picker {
    pub id: u64,
    /// The device's name, for the title.
    pub device: String,
    pub apps: Apps,
    pub query: String,
    /// The chosen entry, by index in the list.
    pub selected: Option<usize>,
    /// The first grid row shown.
    pub first_row: usize,
    /// The chosen app is being started.
    pub starting: bool,
    /// The label of the app being started, for the failure line.
    pub app: Option<String>,
    /// The daemon accepted the start; the link's state settles it.
    pub accepted: bool,
    /// The icons the phone's apps have, as far as they arrived.
    pub icons: Icons,
    /// Tiles per row as the last frame laid them; the keys move by it.
    columns: Cell<usize>,
    /// Grid rows the last frame had room for.
    rows: Cell<usize>,
    wheel: f32,
}

impl Picker {
    pub fn new(id: u64, device: &str) -> Picker {
        Picker {
            id,
            device: device.to_owned(),
            apps: Apps::Loading,
            query: String::new(),
            selected: None,
            first_row: 0,
            starting: false,
            app: None,
            accepted: false,
            icons: Icons::default(),
            // Until the first frame says how many the dialog holds.
            columns: Cell::new(3),
            rows: Cell::new(VISIBLE_ROWS),
            wheel: 0.0,
        }
    }

    /// The phone's answer: its apps, or the daemon's reason word.
    pub fn set_apps(&mut self, answer: Result<Vec<(String, String)>, String>) {
        self.apps = match answer {
            Ok(apps) => Apps::Ready(
                apps.iter()
                    .map(|(label, package)| Entry::new(label, package))
                    .collect(),
            ),
            Err(word) => Apps::Failed(copy::devices::apps_failed(&word)),
        };
        self.selected = None;
        self.first_row = 0;
    }

    /// The indices of the entries the filter keeps, in list order.
    pub fn visible(&self) -> Vec<usize> {
        let Apps::Ready(entries) = &self.apps else {
            return Vec::new();
        };
        let wanted = fold(self.query.trim());
        entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.folded.contains(&wanted))
            .map(|(index, _)| index)
            .collect()
    }

    /// The filter changed to `query`.
    pub fn set_query(&mut self, query: &str) -> bool {
        if self.query == query {
            return false;
        }
        self.query = query.to_owned();
        self.first_row = 0;
        let visible = self.visible();
        if self.selected.is_some_and(|at| !visible.contains(&at)) {
            self.selected = None;
        }
        true
    }

    /// The entry chosen, if any.
    pub fn chosen(&self) -> Option<&Entry> {
        match (&self.apps, self.selected) {
            (Apps::Ready(entries), Some(at)) => entries.get(at),
            _ => None,
        }
    }

    /// The entry Enter in the filter takes: the chosen one, or the only one
    /// the filter keeps.
    pub fn enter_target(&self) -> Option<usize> {
        let visible = self.visible();
        match (self.selected, visible.as_slice()) {
            (Some(at), _) if visible.contains(&at) => Some(at),
            (_, [only]) => Some(*only),
            _ => None,
        }
    }

    /// Chooses the entry `index` and scrolls it into view.
    pub fn select(&mut self, index: usize) {
        self.selected = Some(index);
        if let Some(place) = self.visible().iter().position(|at| *at == index) {
            let row = place / self.columns.get();
            if row < self.first_row {
                self.first_row = row;
            } else if row >= self.first_row + self.rows.get() {
                self.first_row = row + 1 - self.rows.get();
            }
        }
    }

    /// An arrow, Home or End moved the choice; the entry now chosen.
    pub fn step(&mut self, key: ListKey) -> Option<usize> {
        let visible = self.visible();
        let last = visible.len().checked_sub(1)?;
        let place = self
            .selected
            .and_then(|at| visible.iter().position(|v| *v == at));
        let target = match (key, place) {
            // A character typed on a tile moves nothing.
            (ListKey::Char(_), _) => return None,
            (ListKey::Home, _) | (_, None) => 0,
            (ListKey::End, _) => last,
            (ListKey::Left, Some(p)) => p.saturating_sub(1),
            (ListKey::Right, Some(p)) => (p + 1).min(last),
            (ListKey::Up, Some(p)) => p.saturating_sub(self.columns.get()),
            (ListKey::Down, Some(p)) => (p + self.columns.get()).min(last),
            (_, Some(p)) => p,
        };
        let index = *visible.get(target)?;
        self.select(index);
        Some(index)
    }

    /// The wheel moved `dy` px (positive goes down); true when the rows
    /// shown changed.
    pub fn scroll(&mut self, dy: f32) -> bool {
        self.wheel += dy;
        let rows = (self.wheel / WHEEL_ROW).trunc();
        if rows == 0.0 {
            return false;
        }
        self.wheel -= rows * WHEEL_ROW;
        let total = self.visible().len().div_ceil(self.columns.get());
        let last = total.saturating_sub(self.rows.get());
        let first = (self.first_row as f32 + rows).clamp(0.0, last as f32) as usize;
        std::mem::replace(&mut self.first_row, first) != first
    }
}

/// The dialog.
pub(super) fn dialog(picker: &Picker, cx: &ViewCx<'_>) -> View {
    let scale = &cx.theme.type_scale;
    let width = content_width(cx.theme, cx.size.0);
    let mut dialog = full(view::col(Key::named("magnetita-picker")).gap(cx.theme.spacing.md))
        .child(view::text(
            Key::named("magnetita-picker-title"),
            &copy::devices::picker_title(&picker.device),
            style(scale.title, Weight::Semibold, Role::TextHi),
        ))
        .child(text_field(
            keys::app_search(),
            SEARCH_FIELD,
            copy::devices::PICKER_SEARCH,
            None,
            true,
            cx,
        ));
    let ready = matches!(picker.apps, Apps::Ready(_));
    dialog = dialog.child(match &picker.apps {
        Apps::Loading => {
            let mut row = centred(
                full(view::row(Key::named("magnetita-picker-loading")))
                    .gap(cx.theme.spacing.sm)
                    .padding_xy(0.0, cx.theme.spacing.xl),
            )
            .child(spinner(Key::named("magnetita-picker-spinner"), cx))
            .child(
                view::text(
                    Key::named("magnetita-picker-loading-text"),
                    copy::devices::PICKER_LOADING,
                    style(scale.row_secondary, Weight::Regular, Role::TextLo),
                )
                .wrap()
                .min_width(0.0),
            );
            row.style.justify_content = JustifyContent::CENTER;
            row
        }
        Apps::Failed(line) => centred(
            full(view::row(Key::named("magnetita-picker-failed")))
                .gap(cx.theme.spacing.sm)
                .padding_xy(0.0, cx.theme.spacing.lg),
        )
        .child(
            view::icon(
                Key::named("magnetita-picker-failed-icon"),
                "circle-alert",
                icon::SM,
            )
            .tint(Role::Danger),
        )
        .child(
            view::text(
                Key::named("magnetita-picker-failed-text"),
                line,
                style(scale.row_secondary, Weight::Regular, Role::Danger),
            )
            .max_width(width - icon::SM - cx.theme.spacing.sm),
        ),
        Apps::Ready(entries) => grid(picker, entries, width, cx),
    });
    let mut buttons = view::row(Key::named("magnetita-picker-buttons")).gap(cx.theme.spacing.sm);
    buttons.style.justify_content = JustifyContent::FLEX_END;
    buttons = full(buttons).child(button(
        keys::app_cancel(),
        copy::devices::PICKER_CANCEL,
        ButtonKind::Cancel,
        true,
        cx,
    ));
    if ready {
        buttons = buttons.child(button(
            keys::app_reflect(),
            copy::devices::PICKER_REFLECT,
            ButtonKind::Main,
            picker.selected.is_some() && !picker.starting,
            cx,
        ));
    }
    dialog.child(buttons)
}

fn grid(picker: &Picker, entries: &[Entry], width: f32, cx: &ViewCx<'_>) -> View {
    let visible = picker.visible();
    let mut column = full(view::col(Key::named("magnetita-picker-grid")).gap(cx.theme.spacing.xs));
    if visible.is_empty() {
        return column.child(view::text(
            Key::named("magnetita-picker-none"),
            copy::devices::PICKER_NONE,
            style(
                cx.theme.type_scale.row_secondary,
                Weight::Regular,
                Role::TextLo,
            ),
        ));
    }
    let gap = cx.theme.spacing.xs;
    let columns = columns(width, gap);
    picker.columns.set(columns);
    let rows = rows_for(cx.theme, cx.size.1);
    picker.rows.set(rows);
    let tile_width = tile_width(width, columns, gap);
    for (row, indices) in visible
        .chunks(columns)
        .enumerate()
        .skip(picker.first_row)
        .take(rows)
    {
        let mut line = view::row(Key::indexed("magnetita-picker-row", row as u64)).gap(gap);
        for index in indices {
            if let Some(entry) = entries.get(*index) {
                let selected = picker.selected == Some(*index);
                line = line.child(tile(entry, *index, selected, tile_width, picker, cx));
            }
        }
        column = column.child(line);
    }
    column
}

fn tile(
    entry: &Entry,
    index: usize,
    selected: bool,
    width: f32,
    picker: &Picker,
    cx: &ViewCx<'_>,
) -> View {
    let scale = &cx.theme.type_scale;
    let at = index as u64;
    let glyph = match picker.icons.handle(&entry.package) {
        // The phone's own icon, which carries its shape and its corners.
        Some(handle) => view::col(Key::indexed("magnetita-app-glyph", at))
            .size(GLYPH, GLYPH)
            .child(
                view::picture(
                    Key::indexed("magnetita-app-icon", at),
                    handle.id,
                    handle.size,
                    0.0,
                )
                .size(GLYPH, GLYPH),
            ),
        None => {
            let mut glyph = view::col(Key::indexed("magnetita-app-glyph", at))
                .size(GLYPH, GLYPH)
                .radius(cx.theme.metrics.radius.row)
                .fill(entry.tint());
            glyph.style.align_items = AlignItems::CENTER;
            glyph.style.justify_content = JustifyContent::CENTER;
            glyph.child(view::text(
                Key::indexed("magnetita-app-initial", at),
                &entry.initial(),
                style(scale.row_title, Weight::Semibold, Role::Canvas),
            ))
        }
    };
    let mut node = view::col(Key::indexed("magnetita-app-tile", at))
        .size(width, TILE_HEIGHT)
        .radius(cx.theme.radius_md)
        .gap(cx.theme.spacing.xs)
        .label(entry.label.clone())
        .ring_outside(border::FOCUS)
        .child(glyph)
        .child(
            view::text(
                Key::indexed("magnetita-app-label", at),
                &entry.label,
                style(scale.caption, Weight::Regular, Role::TextHi),
            )
            .elide()
            .max_width((width - 2.0 * cx.theme.spacing.xs).max(0.0)),
        )
        .interactive()
        .focusable();
    node.style.align_items = AlignItems::CENTER;
    node.style.justify_content = JustifyContent::CENTER;
    if selected {
        node = tile_selected(node, cx.theme);
    }
    node
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_columns_follow_the_width_and_the_tiles_fill_it() {
        let theme = Theme::dark();
        let gap = theme.spacing.xs;
        let width = content_width(&theme, 1000.0);
        assert_eq!(width, control::DIALOG_WIDTH - 2.0 * theme.spacing.lg);
        let n = columns(width, gap);
        assert_eq!(n, 3);
        let tile = tile_width(width, n, gap);
        assert!(tile >= MIN_TILE_WIDTH);
        let row = tile * n as f32 + gap * (n - 1) as f32;
        assert!((row - width).abs() < 0.01, "{row} of {width}");
        // A narrower window holds fewer, a wider one more, never none.
        assert_eq!(columns(MIN_TILE_WIDTH * 2.0 + gap, gap), 2);
        assert_eq!(columns(MIN_TILE_WIDTH * 4.0 + gap * 3.0, gap), 4);
        assert_eq!(columns(10.0, gap), 1);
        assert_eq!(columns(0.0, gap), 1);
        // A window narrower than the card shrinks it.
        assert!(content_width(&theme, 300.0) < width);
    }
}
