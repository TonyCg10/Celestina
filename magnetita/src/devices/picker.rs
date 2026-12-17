//! The app picker (`Una app` > `Elegir en el PC`): the phone's launchable
//! apps as tiles with an initial on a tint of the package, a filter and the
//! dialog's view (board `Espejo-botones`).

use celestina_app::{
    controls::{button, spinner, text_field, ButtonKind},
    View, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{border, control, icon, radius, spacing};
use celestina_ui::{view, FieldId, Key, ListKey};
use taffy::{AlignItems, JustifyContent};

use super::keys;
use crate::{
    copy,
    look::{centred, full, style},
};

/// The field of the picker's filter.
pub const SEARCH_FIELD: FieldId = FieldId(0x7002);
/// Tiles per row: what the dialog's width holds.
pub const COLUMNS: usize = 3;
/// Rows the dialog shows at once; the wheel and the arrow keys move the rest
/// into view (a scroll area needs a frame tick this page does not get).
pub const VISIBLE_ROWS: usize = 3;
/// A tile's width and height. Token candidates: no token names them.
const TILE_WIDTH: f32 = 92.0;
const TILE_HEIGHT: f32 = 84.0;
/// The coloured square with the initial.
const GLYPH: f32 = 40.0;
const GLYPH_RADIUS: f32 = 12.0;
/// The wheel's travel that moves the grid one row.
const WHEEL_ROW: f32 = 30.0;
/// Characters of a label a tile shows before the ellipsis.
const LABEL_CHARS: usize = 12;
/// The tints a package's hash picks from.
const TINTS: [Role; 6] = [
    Role::GlyphAccentBlue,
    Role::GlyphAccentViolet,
    Role::GlyphAccentCyan,
    Role::GlyphAccentGreen,
    Role::GlyphAccentAmber,
    Role::GlyphAccentCoral,
];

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
            let row = place / COLUMNS;
            if row < self.first_row {
                self.first_row = row;
            } else if row >= self.first_row + VISIBLE_ROWS {
                self.first_row = row + 1 - VISIBLE_ROWS;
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
            (ListKey::Home, _) | (_, None) => 0,
            (ListKey::End, _) => last,
            (ListKey::Left, Some(p)) => p.saturating_sub(1),
            (ListKey::Right, Some(p)) => (p + 1).min(last),
            (ListKey::Up, Some(p)) => p.saturating_sub(COLUMNS),
            (ListKey::Down, Some(p)) => (p + COLUMNS).min(last),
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
        let total = self.visible().len().div_ceil(COLUMNS);
        let last = total.saturating_sub(VISIBLE_ROWS);
        let first = (self.first_row as f32 + rows).clamp(0.0, last as f32) as usize;
        std::mem::replace(&mut self.first_row, first) != first
    }
}

/// The dialog.
pub(super) fn dialog(picker: &Picker, cx: &ViewCx<'_>) -> View {
    let scale = &cx.theme.type_scale;
    let width = control::DIALOG_WIDTH - 2.0 * spacing::LG;
    let mut dialog = full(view::col(Key::named("magnetita-picker")).gap(spacing::MD))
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
                    .gap(spacing::SM)
                    .padding_xy(0.0, spacing::XL),
            )
            .child(spinner(Key::named("magnetita-picker-spinner"), cx))
            .child(view::text(
                Key::named("magnetita-picker-loading-text"),
                copy::devices::PICKER_LOADING,
                style(scale.row_secondary, Weight::Regular, Role::TextLo),
            ));
            row.style.justify_content = JustifyContent::CENTER;
            row
        }
        Apps::Failed(line) => centred(
            full(view::row(Key::named("magnetita-picker-failed")))
                .gap(spacing::SM)
                .padding_xy(0.0, spacing::LG),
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
            .max_width(width - icon::SM - spacing::SM),
        ),
        Apps::Ready(entries) => grid(picker, entries, cx),
    });
    let mut buttons = view::row(Key::named("magnetita-picker-buttons")).gap(spacing::SM);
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

fn grid(picker: &Picker, entries: &[Entry], cx: &ViewCx<'_>) -> View {
    let visible = picker.visible();
    let mut column = full(view::col(Key::named("magnetita-picker-grid")).gap(spacing::XS));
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
    for (row, indices) in visible
        .chunks(COLUMNS)
        .enumerate()
        .skip(picker.first_row)
        .take(VISIBLE_ROWS)
    {
        let mut line = view::row(Key::indexed("magnetita-picker-row", row as u64)).gap(spacing::XS);
        for index in indices {
            if let Some(entry) = entries.get(*index) {
                line = line.child(tile(entry, *index, picker.selected == Some(*index), cx));
            }
        }
        column = column.child(line);
    }
    column
}

fn tile(entry: &Entry, index: usize, selected: bool, cx: &ViewCx<'_>) -> View {
    let scale = &cx.theme.type_scale;
    let at = index as u64;
    let mut glyph = view::col(Key::indexed("magnetita-app-glyph", at))
        .size(GLYPH, GLYPH)
        .radius(GLYPH_RADIUS)
        .fill(entry.tint());
    glyph.style.align_items = AlignItems::CENTER;
    glyph.style.justify_content = JustifyContent::CENTER;
    let glyph = glyph.child(view::text(
        Key::indexed("magnetita-app-initial", at),
        &entry.initial(),
        style(scale.row_title, Weight::Semibold, Role::Canvas),
    ));
    let label: String = if entry.label.chars().count() > LABEL_CHARS {
        let cut: String = entry.label.chars().take(LABEL_CHARS - 1).collect();
        format!("{cut}\u{2026}")
    } else {
        entry.label.clone()
    };
    let mut node = view::col(Key::indexed("magnetita-app-tile", at))
        .size(TILE_WIDTH, TILE_HEIGHT)
        .radius(radius::MD)
        .gap(spacing::XS)
        .label(entry.label.clone())
        .ring_outside(border::FOCUS)
        .child(glyph)
        .child(view::text(
            Key::indexed("magnetita-app-label", at),
            &label,
            style(scale.caption, Weight::Regular, Role::TextHi),
        ))
        .interactive()
        .focusable();
    node.style.align_items = AlignItems::CENTER;
    node.style.justify_content = JustifyContent::CENTER;
    if selected {
        node = node
            .fill(Role::SurfaceSelected)
            .stroke(Role::Accent)
            .stroke_width(2.0);
    }
    node
}
