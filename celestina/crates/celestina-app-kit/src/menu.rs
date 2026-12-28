//! Menu model and rows (item kinds, icons, key hints, swatches, separators,
//! section labels, submenu chevron), host-free; `celestina-app` keeps the popup.
#![forbid(unsafe_code)]

use celestina_paint::{
    silhouette_slices_within, Color, PixmapId, Rect, Role, TextStyle, Theme, Weight,
};
use celestina_tokens::generated::{border, control, icon, opacity, Rgba};
use celestina_ui::{view, DrawPart, DrawShape, Ink, Key, View};
use celestina_wayland::{AnchorEdge, Gravity, Placement};
use taffy::{AlignItems, LengthPercentageAuto};

use crate::selection;

#[cfg(test)]
mod tests;

/// A separator row's height, logical px. Batch 2 §2.
pub const SEPARATOR_HEIGHT: f32 = 9.0;
/// A section label row's height. Batch 2 §2.
pub const SECTION_HEIGHT: f32 = 26.0;
/// The side of a row's leading app image or icon slot. Batch 2 §3.
pub const LEAD_SIZE: f32 = 18.0;

/// What an item of a menu is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuItemKind {
    /// An action.
    Action,
    /// One option of a set; the `current` one is marked with a check and the
    /// accent.
    Choice { current: bool },
    /// An action that destroys something, in the danger tone.
    Destructive,
    /// A hairline between groups; never focused or picked.
    Separator,
    /// A small caption over a group; never focused or picked.
    Section,
}

/// The leading mark of a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuIcon {
    /// A semantic icon of the style's set.
    Semantic(&'static str),
    /// An image the app uploaded (an application's icon), drawn at 18 px.
    Image(PixmapId),
}

/// One item of a menu (`AppCx::open_menu`).
#[derive(Clone, Debug, PartialEq)]
pub struct MenuItem {
    pub label: String,
    /// A second line under the label, which makes the row a tall one.
    pub detail: Option<String>,
    pub kind: MenuItemKind,
    /// A disabled item is shown dimmed; the keys and the pointer skip it.
    pub enabled: bool,
    pub icon: Option<MenuIcon>,
    /// The key hint that ends the row, such as `Ctrl+V`.
    pub key: Option<String>,
    /// A colour chip in the leading slot.
    pub swatch: Option<Rgba>,
    /// A non-empty list makes the row open a menu beside it.
    pub submenu: Vec<MenuItem>,
}

impl Default for MenuItem {
    fn default() -> MenuItem {
        MenuItem {
            label: String::new(),
            detail: None,
            kind: MenuItemKind::Action,
            enabled: true,
            icon: None,
            key: None,
            swatch: None,
            submenu: Vec::new(),
        }
    }
}

impl MenuItem {
    /// A hairline between groups.
    pub fn separator() -> MenuItem {
        MenuItem {
            kind: MenuItemKind::Separator,
            ..MenuItem::default()
        }
    }

    /// A caption over a group.
    pub fn section(label: &str) -> MenuItem {
        MenuItem {
            label: label.to_owned(),
            kind: MenuItemKind::Section,
            ..MenuItem::default()
        }
    }

    /// Whether the keys and the pointer can reach it.
    pub fn selectable(&self) -> bool {
        self.enabled && !matches!(self.kind, MenuItemKind::Separator | MenuItemKind::Section)
    }

    fn height(&self, theme: &Theme) -> f32 {
        match self.kind {
            MenuItemKind::Separator => SEPARATOR_HEIGHT,
            MenuItemKind::Section => SECTION_HEIGHT,
            _ if self.detail.is_some() => theme.metrics.large_row,
            _ => theme.metrics.floating_row,
        }
    }

    fn has_lead(&self) -> bool {
        self.icon.is_some() || self.swatch.is_some()
    }
}

/// The menu's card.
pub fn menu_key() -> Key {
    Key::named("app-menu")
}

/// The row of item `index`.
pub fn item_key(index: usize) -> Key {
    Key::indexed("app-menu-item", index as u64)
}

/// A part of the row keyed `row`.
pub fn part(row: Key, name: &str) -> Key {
    Key::named(&format!("{row:?}/{name}"))
}

/// The check that marks the current choice of the row keyed `row`.
pub fn check_key(row: Key) -> Key {
    part(row, "check")
}

/// The label of the row keyed `row`.
pub fn label_key(row: Key) -> Key {
    part(row, "label")
}

/// The second line of the row keyed `row`.
pub fn detail_key(row: Key) -> Key {
    part(row, "detail")
}

/// The key hint of the row keyed `row`.
pub fn hint_key(row: Key) -> Key {
    part(row, "hint")
}

/// The swatch of the row keyed `row`.
pub fn swatch_key(row: Key) -> Key {
    part(row, "swatch")
}

/// The submenu chevron of the row keyed `row`.
pub fn chevron_key(row: Key) -> Key {
    part(row, "chevron")
}

/// The logical size of a menu of `items`: the menu's width, and each row's
/// height inside the menu's padding.
pub fn menu_size(items: &[MenuItem], theme: &Theme) -> (f32, f32) {
    let rows: f32 = items.iter().map(|item| item.height(theme)).sum();
    // A second line is a sentence: it gets a dialog's width.
    let width = if items.iter().any(|item| item.detail.is_some()) {
        control::DIALOG_WIDTH
    } else {
        control::MENU_WIDTH
    };
    (width, rows + 2.0 * theme.metrics.plate_padding)
}

/// Where a submenu of width `sub_w` opens: beside the menu `parent`, flipped
/// to its left when it would leave `bounds_w`. Returns the x of its left edge
/// and whether it flipped; its top is the row's top less the padding.
pub fn submenu_origin(
    row: Rect,
    parent: Rect,
    sub_w: f32,
    bounds_w: f32,
    theme: &Theme,
) -> ((f32, f32), bool) {
    let right = parent.x + parent.w;
    let top = row.y - theme.metrics.plate_padding;
    if right + sub_w <= bounds_w {
        ((right, top), false)
    } else {
        ((parent.x - sub_w, top), true)
    }
}

/// The tallest slice of a glass surface's blur region, logical px (design
/// §5.2: at most 2). No token names it.
const BLUR_STEP: f32 = 2.0;

/// The menu hangs from the bottom-right corner of `anchor`, growing down and
/// left, the extra-small spacing below it; the compositor may flip it.
pub fn placement(anchor: Rect, theme: &Theme) -> Placement {
    Placement {
        anchor,
        anchor_edge: AnchorEdge::BottomRight,
        gravity: Gravity::BottomLeft,
        offset: (0, theme.spacing.xs.round() as i32),
    }
}

/// The placement of a menu hung at `point` (a right click): its top left
/// corner the small spacing right of and below the point, so the pointer
/// does not cover its first row; the compositor flips or slides it near an
/// edge.
pub fn placement_at(point: (f32, f32), theme: &Theme) -> Placement {
    Placement {
        anchor: Rect {
            x: point.0,
            y: point.1,
            w: 1.0,
            h: 1.0,
        },
        anchor_edge: AnchorEdge::TopLeft,
        gravity: Gravity::BottomRight,
        offset: (
            theme.spacing.sm.round() as i32,
            theme.spacing.sm.round() as i32,
        ),
    }
}

/// The blur region of a level 3 glass surface covering `whole` at `radius`:
/// slices that stay inside its rounded corners.
pub fn glass_blur_region(whole: Rect, radius: f32) -> Vec<Rect> {
    silhouette_slices_within(whole, radius, BLUR_STEP)
}

/// The selectable item after `at` going `down` or up, stopping at the ends;
/// with none at `at`, Down takes the first and Up the last.
pub fn step_selectable(items: &[MenuItem], at: Option<usize>, down: bool) -> Option<usize> {
    let mut live = items
        .iter()
        .enumerate()
        .filter(|(_, item)| item.selectable())
        .map(|(index, _)| index);
    match (at, down) {
        (None, true) => live.next(),
        (None, false) => live.next_back(),
        (Some(at), true) => live.find(|&index| index > at),
        (Some(at), false) => live.rev().find(|&index| index < at),
    }
}

/// What entering the submenu of `row` gives: the row and its first selectable
/// item; `None` when the row opens no submenu.
pub fn submenu_entry(items: &[MenuItem], row: usize) -> Option<(usize, Option<usize>)> {
    let item = items.get(row).filter(|item| item.selectable())?;
    (!item.submenu.is_empty()).then(|| (row, step_selectable(&item.submenu, None, true)))
}

fn text_style(size: f32, weight: Weight, role: Role) -> TextStyle {
    TextStyle {
        size,
        weight,
        tabular: false,
        role,
    }
}

/// The card of `items` on the liquid (its rim over the compositor's blur, the
/// opaque fallback and hairline without it), one row each. `ink(index, item)`
/// is the plate of a selectable row: the app owns the pointer glide.
pub fn menu_view(
    items: &[MenuItem],
    theme: &Theme,
    ink: &mut dyn FnMut(usize, &MenuItem) -> Ink,
) -> View {
    let (w, h) = menu_size(items, theme);
    let lead = items.iter().any(MenuItem::has_lead);
    let rows: Vec<View> = items
        .iter()
        .enumerate()
        .map(|(index, item)| match item.kind {
            MenuItemKind::Separator => separator_row(index, theme),
            MenuItemKind::Section => section_row(index, item, theme),
            _ => item_row(index, item, lead, theme, ink),
        })
        .collect();
    view::col(menu_key())
        .haze(theme.radius_lg)
        .clip()
        .size(w, h)
        .padding(theme.metrics.plate_padding)
        .children(rows)
}

fn separator_row(index: usize, theme: &Theme) -> View {
    let key = item_key(index);
    let inset = (SEPARATOR_HEIGHT - border::HAIRLINE) / 2.0;
    view::row(key)
        .height(SEPARATOR_HEIGHT)
        .padding_xy(theme.spacing.md, inset)
        .child(
            view::row(part(key, "line"))
                .fill(Role::Divider)
                .height(border::HAIRLINE)
                .grow(),
        )
}

/// Upper case and faint; the style's letter spacing (`SECTION_LETTER_SPACING`)
/// is not drawable: `TextStyle` has no tracking.
fn section_row(index: usize, item: &MenuItem, theme: &Theme) -> View {
    let key = item_key(index);
    let style = text_style(theme.type_scale.mini, Weight::Semibold, Role::TextFaint);
    let mut row = view::row(key)
        .height(SECTION_HEIGHT)
        .padding_xy(theme.spacing.md, 0.0)
        .child(view::text(
            label_key(key),
            &item.label.to_uppercase(),
            style,
        ));
    row.style.align_items = AlignItems::CENTER;
    row
}

/// The row of item `index`: control height, menu-row radius, the leading
/// mark, the label, the key hint, the check of the current choice or the
/// chevron of a submenu. A disabled row is dimmed and takes nothing.
fn item_row(
    index: usize,
    item: &MenuItem,
    lead: bool,
    theme: &Theme,
    ink: &mut dyn FnMut(usize, &MenuItem) -> Ink,
) -> View {
    let key = item_key(index);
    let current = item.kind == MenuItemKind::Choice { current: true };
    let tone = if !item.enabled {
        Role::TextFaint
    } else {
        match item.kind {
            MenuItemKind::Choice { current: true } => Role::AccentLink,
            MenuItemKind::Destructive => Role::Danger,
            _ => Role::TextHi,
        }
    };
    let plate = if item.selectable() {
        ink(index, item)
    } else {
        Ink::of(Role::SurfaceHover).alpha(0.0)
    };
    // White label only where a red glyph carries the danger; an item without
    // a semantic glyph keeps its red label.
    let red_glyph = lead && matches!(item.icon, Some(MenuIcon::Semantic(_)));
    let label_tone = if item.kind == MenuItemKind::Destructive
        && item.enabled
        && theme.material.danger_glyph_only
        && red_glyph
    {
        Role::TextHi
    } else {
        tone
    };
    let mut label = view::text(
        label_key(key),
        &item.label,
        text_style(theme.type_scale.body, Weight::Regular, label_tone),
    )
    .grow();
    label.style.min_size.width = LengthPercentageAuto::length(0.0);
    if let Some(detail) = &item.detail {
        let mut lines = view::col(part(key, "lines"))
            .child(view::text(
                label_key(key),
                &item.label,
                text_style(theme.type_scale.body, Weight::Regular, label_tone),
            ))
            .child(view::text(
                detail_key(key),
                detail,
                text_style(
                    theme.type_scale.row_secondary,
                    Weight::Regular,
                    Role::TextLo,
                ),
            ))
            .grow();
        lines.style.min_size.width = LengthPercentageAuto::length(0.0);
        label = lines;
    }
    let radius = theme.metrics.radius.row;
    let mut row = view::draw(key, plate_parts(plate, radius))
        .radius(radius)
        .height(item.height(theme))
        .padding_xy(theme.spacing.md, 0.0)
        .gap(theme.spacing.sm);
    row.style.align_items = AlignItems::CENTER;
    if lead {
        row = row.child(lead_mark(key, item, tone, theme.metrics.radius.xs));
    }
    row = row.child(label);
    if current {
        let mut mark = selection::mark(part(key, "selected"), radius).absolute(0.0, 0.0);
        mark.style.inset.right = LengthPercentageAuto::length(0.0);
        mark.style.inset.bottom = LengthPercentageAuto::length(0.0);
        row = row.child(mark);
        // Else the mark spans the card, not the row.
        row.style.position = taffy::Position::Relative;
    }
    if let Some(hint) = &item.key {
        row = row.child(view::text(
            hint_key(key),
            hint,
            text_style(theme.type_scale.caption, Weight::Regular, Role::TextLo),
        ));
    }
    if !item.submenu.is_empty() {
        row = row.child(view::icon(chevron_key(key), "chevron-right", icon::SM).tint(Role::TextLo));
    } else if current {
        row = row.child(view::icon(check_key(key), "check", icon::SM).tint(Role::AccentLink));
    }
    if item.selectable() {
        row.interactive().focusable()
    } else {
        row.opacity(opacity::DISABLED_CONTENT)
    }
}

fn plate_parts(ink: Ink, radius: f32) -> Vec<DrawPart> {
    vec![DrawPart {
        shape: DrawShape::Plate { radius },
        ink,
    }]
}

/// The chip of a swatch row: `colour` as it is in every theme, inside a
/// hairline outline.
fn swatch(key: Key, colour: Rgba, round: f32) -> View {
    let side = control::MENU_SWATCH_SIZE;
    let rect = Rect {
        x: 0.0,
        y: 0.0,
        w: side,
        h: side,
    };
    let part = |shape, ink| DrawPart { shape, ink };
    view::draw(
        key,
        vec![
            part(
                DrawShape::Fill {
                    rect,
                    radius: round,
                },
                Ink::literal(Color(colour.r, colour.g, colour.b, colour.a)),
            ),
            part(
                DrawShape::Edge {
                    rect,
                    radius: round,
                    width: border::HAIRLINE,
                },
                Ink::of(Role::DividerStrong),
            ),
        ],
    )
    .size(side, side)
    .radius(round)
}

/// The leading slot, 18 px square: an app image, a semantic icon, a swatch
/// (14 px, hairline-outlined) or empty space that keeps the labels aligned.
fn lead_mark(row: Key, item: &MenuItem, tone: Role, swatch_radius: f32) -> View {
    let slot = view::row(part(row, "lead")).size(LEAD_SIZE, LEAD_SIZE);
    let (mark, side) = match (item.icon, item.swatch) {
        (Some(MenuIcon::Image(id)), _) => (
            view::image(part(row, "app"), id, 1.0).size(LEAD_SIZE, LEAD_SIZE),
            LEAD_SIZE,
        ),
        (Some(MenuIcon::Semantic(name)), _) => {
            let tint = if tone == Role::TextHi {
                Role::TextLo
            } else {
                tone
            };
            (
                view::icon(part(row, "icon"), name, LEAD_SIZE).tint(tint),
                LEAD_SIZE,
            )
        }
        (None, Some(colour)) => (
            swatch(swatch_key(row), colour, swatch_radius),
            control::MENU_SWATCH_SIZE,
        ),
        (None, None) => return slot,
    };
    let inset = (LEAD_SIZE - side) / 2.0;
    slot.padding_xy(inset, inset).child(mark)
}
