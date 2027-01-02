//! The workspaces sheet's list (CEL-D-005): one row per workspace of the
//! Island's output, each with its windows' icons. The Island builds it from
//! [`crate::island::workspaces::rows_for`] and the model's windows.

use celestina_app_kit::selection;
use celestina_paint::{IconKey, Role, TextStyle, Theme, Weight};
use celestina_ui::{view, Key, Plate, View, ViewKind};
use taffy::{AlignItems, Dimension, JustifyContent, Position};

use crate::{
    copy,
    island::{
        view::{centred, text_style},
        workspaces::{window_order, MissionWindow, Row},
    },
    notifications::banners::line,
    pieces::workspaces,
    providers::niri::Window,
    sheet::{
        mission::Shots,
        spread::{Place, CARD_H, CARD_W},
        subtitle::{subtitle, SUBTITLE_H},
    },
};

/// The list's width, logical px.
pub const LIST_W: f32 = crate::widths::MENU_SHORT;
/// The list's width with a row unfolded and its card at full height.
pub const WIDE_W: f32 = 780.0;
/// The gap between an unfolded row's header and its card.
pub const CARD_GAP: f32 = 4.0;
/// A title pill's least height, its side padding, its gap under the picture, the
/// icon in it, and the gap between the icon and the title.
pub const PILL_H: f32 = 18.0;
pub const PILL_PAD: f32 = 8.0;
pub const PILL_GAP: f32 = 4.0;
pub const PILL_ICON: f32 = 14.0;
pub const PILL_ICON_GAP: f32 = 6.0;
/// The application icon in a picture that has no picture yet.
const PICTURE_ICON: f32 = 24.0;
/// The focused picture's outline, and the keyboard ring's distance from the
/// tile.
const FOCUS_STROKE_W: f32 = 1.5;
const FOCUS_RING_OUTSET: f32 = 4.0;
/// The gap between rows.
const ROW_GAP: f32 = 2.0;
/// A row's horizontal padding and the gap between its parts.
const ROW_PAD_X: f32 = 10.0;
const ROW_INNER_GAP: f32 = 10.0;
/// The width of a numbered label.
const NUMBER_W: f32 = 18.0;
/// A window icon's size and the gap between two.
const ICON_SIZE: f32 = 20.0;
const ICON_GAP: f32 = 6.0;
/// The most icons a row shows before `+N`: six icons and their gaps are 150
/// px, which with `+N` fits the 176 px a row leaves after its label.
pub const MAX_ICONS: usize = 6;
/// The longest name a row shows, in grapheme clusters, the ellipsis included,
/// and the widest its label gets: a long name never pushes the icons out.
const MAX_NAME_GRAPHEMES: usize = 12;
const MAX_NAME_W: f32 = 96.0;
const FALLBACK_ICON: &str = "app-window";

/// The list's root.
#[must_use]
pub fn list_key() -> Key {
    Key::named("ws-list")
}

/// The row of workspace `id`.
#[must_use]
pub fn row_key(id: u64) -> Key {
    Key::indexed("ws-row", id)
}

/// The column holding the row of workspace `id` and, open, its card.
#[must_use]
pub fn item_key(id: u64) -> Key {
    Key::indexed("ws-item", id)
}

/// The card of the unfolded row of workspace `id`.
#[must_use]
pub fn card_key(id: u64) -> Key {
    Key::indexed("ws-card", id)
}

/// What the card of workspace `id` holds: painted apart from the list.
#[must_use]
pub fn card_content_key(id: u64) -> Key {
    Key::indexed("ws-card-in", id)
}

/// The count of windows at the end of the open row of workspace `id`.
#[must_use]
pub fn count_key(id: u64) -> Key {
    Key::indexed("ws-count", id)
}

/// The tile of `window`: its picture and its pill.
#[must_use]
pub fn tile_key(window: u64) -> Key {
    Key::indexed("ws-win", window)
}

/// The picture box of `window`.
#[must_use]
pub fn picture_key(window: u64) -> Key {
    Key::indexed("ws-pic", window)
}

/// The picture of `window` in its picture box.
#[must_use]
pub fn shot_key(window: u64) -> Key {
    Key::indexed("ws-shot", window)
}

/// What lies over the picture of `window`: the hover and the outline.
#[must_use]
pub fn shot_over_key(window: u64) -> Key {
    Key::indexed("ws-shot-over", window)
}

/// The title pill of `window`.
#[must_use]
pub fn pill_key(window: u64) -> Key {
    Key::indexed("ws-pill", window)
}

/// The title in the pill of `window`.
#[must_use]
pub fn pill_title_key(window: u64) -> Key {
    Key::indexed("ws-pill-title", window)
}

/// The list's size for `rows` workspaces, logical px: the subtitle, the
/// rows, the gap after each of them and the padding.
#[must_use]
pub fn list_size(theme: &Theme, rows: usize) -> (f32, f32) {
    let n = rows as f32;
    let pads = theme.spacing.xs + theme.spacing.sm;
    (
        LIST_W,
        pads + SUBTITLE_H + n * theme.row_height + n * ROW_GAP,
    )
}

/// The top of the item of the row at `pos`, and the item's left edge, in the
/// list's coordinates: the rows above it carry no card.
#[must_use]
pub fn item_origin(theme: &Theme, pos: usize) -> (f32, f32) {
    let step = theme.row_height + ROW_GAP;
    (
        theme.spacing.sm,
        theme.spacing.xs + SUBTITLE_H + ROW_GAP + pos as f32 * step,
    )
}

/// A title pill's height: [`PILL_H`], taller when its line needs it.
fn pill_h(theme: &Theme) -> f32 {
    PILL_H.max(line(theme.type_scale.row_secondary))
}

/// [`list_size`] with a card `card` tall (its box height now) under a row:
/// the list widens with the card on the card's own spring, so `card` may pass
/// [`CARD_H`] in the overshoot. Without a card it is [`list_size`].
#[must_use]
pub fn list_size_with(theme: &Theme, rows: usize, card: Option<f32>) -> (f32, f32) {
    let (w, h) = list_size(theme, rows);
    match card {
        Some(card) => (w + (WIDE_W - w) * (card / CARD_H), h + CARD_GAP + card),
        None => (w, h),
    }
}

/// The row of workspace `workspace` unfolded: what its card shows now.
pub struct Unfolded<'a> {
    /// The open row's workspace.
    pub workspace: u64,
    /// How many windows the workspace holds, the ones without a picture
    /// included.
    pub count: usize,
    /// The workspace's windows in the list's order.
    pub windows: &'a [MissionWindow],
    /// Where the pictures go, in the card's coordinates.
    pub places: &'a [Place],
    /// The title shown in each place's pill, in the places' order.
    pub titles: &'a [String],
    /// The card's box height now.
    pub box_h: f32,
    /// The card content's opacity and blur now: the painter's, the view does
    /// not draw them.
    pub content: (f32, f32),
    /// The window whose picture is under the pointer.
    pub hovered: Option<u64>,
    /// The pictures of the windows that have one.
    pub shots: &'a Shots,
}

/// The list: one row per entry of `rows`, in the order given. With a row
/// `unfolded`, the list is as wide as its card asks, every row sits in its
/// own column, and the open row gains its window count and its card.
#[must_use]
pub fn workspaces_view(
    theme: &Theme,
    rows: &[Row],
    windows: &[Window],
    unfolded: Option<&Unfolded<'_>>,
) -> View {
    let list = plain_view(theme, rows, windows);
    match unfolded {
        Some(open) => {
            let ids: Vec<u64> = rows.iter().map(|row| row.id).collect();
            unfold_view(theme, list, &ids, open)
        }
        None => list,
    }
}

/// The list with no row unfolded.
fn plain_view(theme: &Theme, rows: &[Row], windows: &[Window]) -> View {
    let mut list = view::col(list_key())
        .width(LIST_W)
        .padding_sides(theme.spacing.xs, theme.spacing.sm, theme.spacing.sm)
        .gap(ROW_GAP)
        .child(subtitle(
            theme,
            &workspaces::face(),
            copy::WORKSPACES_FALLBACK,
            None,
        ));
    for row in rows {
        list = list.child(row_view(theme, row, windows));
    }
    list
}

/// `list` (a [`workspaces_view`] with nothing unfolded, one row for each of
/// `ids`) with `open`'s row unfolded: the width follows the card, each row is
/// wrapped in its column, and the open one gets the count at the end of its
/// header and its card under it.
#[must_use]
pub fn unfold_view(theme: &Theme, list: View, ids: &[u64], open: &Unfolded<'_>) -> View {
    graft(theme, list, ids, Some(open))
}

/// `list` with each row wrapped in its [`item_key`] column and nothing else
/// changed: what a body shows while no row is unfolded, so a row keeps its
/// node (its focus, its hover) when a card unfolds under it.
#[must_use]
pub fn itemised(theme: &Theme, list: View, ids: &[u64]) -> View {
    graft(theme, list, ids, None)
}

fn graft(theme: &Theme, mut list: View, ids: &[u64], open: Option<&Unfolded<'_>>) -> View {
    if let Some(open) = open {
        list = list.width(list_size_with(theme, ids.len(), Some(open.box_h)).0);
    }
    let children = std::mem::take(&mut list.children);
    for child in children {
        let Some(id) = ids.iter().copied().find(|&id| row_key(id) == child.key) else {
            list.children.push(child);
            continue;
        };
        let mut item = view::col(item_key(id)).gap(CARD_GAP);
        match open.filter(|open| open.workspace == id) {
            Some(open) => {
                item = item
                    .child(with_count(theme, child, id, open.count))
                    .child(card_view(theme, open));
            }
            None => item = item.child(child),
        }
        list.children.push(item);
    }
    list
}

/// The header of the open row with `count` windows at its end.
fn with_count(theme: &Theme, header: View, id: u64, count: usize) -> View {
    header
        .child(view::row(Key::indexed("ws-spacer", id)).grow())
        .child(view::text(
            count_key(id),
            &copy::window_count(count),
            text_style(
                theme.type_scale.caption,
                Weight::Regular,
                true,
                Role::TextLo,
            ),
        ))
}

/// The card: a clipped box holding one tile for each place.
fn card_view(theme: &Theme, open: &Unfolded<'_>) -> View {
    let mut content = view::col(card_content_key(open.workspace))
        .size(CARD_W, CARD_H)
        .absolute(0.0, 0.0);
    for (place, title) in open.places.iter().zip(open.titles) {
        let Some(window) = open.windows.iter().find(|w| w.id == place.window) else {
            continue;
        };
        content = content.child(tile_view(theme, window, place, title, open));
    }
    view::col(card_key(open.workspace))
        .height(open.box_h)
        .radius(theme.radius_md)
        .fill(Role::ControlFill)
        .clip()
        .at_once()
        .child(content.opacity_now(open.content.0).blur_now(open.content.1))
}

/// A window's tile: its picture box and, under it, the title pill.
fn tile_view(
    theme: &Theme,
    window: &MissionWindow,
    place: &Place,
    title: &str,
    open: &Unfolded<'_>,
) -> View {
    let hovered = open.hovered == Some(window.id);
    let rect = place.rect;
    let fill = if hovered {
        Role::ControlHover
    } else {
        Role::ControlFill
    };
    let mut picture = centred(view::row(picture_key(window.id)))
        .size(rect.w, rect.h)
        .radius(theme.radius_sm)
        .fill(fill)
        .child(window_icon(
            Key::indexed("ws-pic-icon", window.id),
            window.icon.as_deref(),
            PICTURE_ICON,
        ));
    picture.style.justify_content = JustifyContent::CENTER;
    if window.focused {
        picture = picture.stroke(Role::Accent).stroke_width(FOCUS_STROKE_W);
    }
    if let Some(shot) = open.shots.get(&window.id) {
        let image = view::picture(shot_key(window.id), shot.id, shot.size, theme.radius_sm);
        let mut over = view::row(shot_over_key(window.id)).radius(theme.radius_sm);
        if hovered {
            over = over.fill(Role::ControlFill);
        }
        if window.focused {
            over = over.stroke(Role::Accent).stroke_width(FOCUS_STROKE_W);
        }
        picture = picture
            .children([image, over].map(|v| v.size(rect.w, rect.h).absolute(0.0, 0.0).at_once()));
    }
    let mut pill = centred(view::row(pill_key(window.id)))
        .height(pill_h(theme))
        .padding_xy(PILL_PAD, 0.0)
        .gap(PILL_ICON_GAP)
        .radius(theme.radius_sm)
        .fill(Role::Scrim)
        .child(window_icon(
            Key::indexed("ws-pill-icon", window.id),
            window.icon.as_deref(),
            PILL_ICON,
        ))
        .child(view::text(
            pill_title_key(window.id),
            title,
            text_style(
                theme.type_scale.row_secondary,
                Weight::Regular,
                false,
                Role::TextHi,
            ),
        ));
    pill.style.max_size.width = taffy::LengthPercentageAuto::length(rect.w);
    let mut tile = view::col(tile_key(window.id))
        .width(rect.w)
        .gap(PILL_GAP)
        .radius(theme.radius_sm)
        .interactive()
        .focusable()
        .ring_outside(FOCUS_RING_OUTSET)
        .absolute(rect.x, rect.y)
        .child(picture)
        .child(pill);
    tile.style.align_items = AlignItems::CENTER;
    tile
}

/// `row` as the current one of its list: the accent wash and the leading bar.
pub(super) fn current_row(mut row: View, key: Key, radius: f32) -> View {
    let mut bar = selection::mark(key, radius).absolute(0.0, 0.0);
    bar.style.size.width = Dimension::percent(1.0);
    bar.style.size.height = Dimension::percent(1.0);
    row.style.position = Position::Relative;
    row.fill(Role::SelectedWash).child(bar)
}

fn row_view(theme: &Theme, row: &Row, windows: &[Window]) -> View {
    let label =
        crate::island::pages::activity::truncate_graphemes(&label_of(row), MAX_NAME_GRAPHEMES);
    let label_role = if row.active {
        Role::TextHi
    } else {
        Role::TextLo
    };
    let mut label_view = view::text(label_key(row.id), &label, label_style(theme, label_role));
    // A short label (a number, named or not) takes the fixed column; a longer
    // name keeps its own width until [`align_labels`] gives all one column.
    if label.chars().count() <= 2 {
        label_view = label_view.width(NUMBER_W);
    } else {
        label_view.style.max_size.width = taffy::LengthPercentageAuto::length(MAX_NAME_W);
    }
    let mut v = centred(view::row(row_key(row.id)))
        .height(theme.row_height)
        .padding_xy(ROW_PAD_X, 0.0)
        .gap(ROW_INNER_GAP)
        .radius(theme.radius_button)
        .interactive()
        .plate(Plate::Row)
        .focusable();
    v = v.child(label_view);
    if row.active {
        v = current_row(v, Key::indexed("ws-row-mark", row.id), theme.radius_button);
    }
    let on = window_order(windows, row.id);
    if on.is_empty() {
        return v.child(view::text(
            Key::indexed("ws-row-empty", row.id),
            copy::WORKSPACE_EMPTY,
            text_style(
                theme.type_scale.body,
                Weight::Regular,
                false,
                Role::TextFaint,
            ),
        ));
    }
    let mut icons = centred(view::row(Key::indexed("ws-row-icons", row.id))).gap(ICON_GAP);
    for window in on.iter().take(MAX_ICONS) {
        icons = icons.child(window_icon(
            Key::indexed("ws-icon", window.id),
            window.icon.as_deref(),
            ICON_SIZE,
        ));
    }
    if on.len() > MAX_ICONS {
        icons = icons.child(view::text(
            Key::indexed("ws-row-more", row.id),
            &copy::more_windows(on.len() - MAX_ICONS),
            text_style(theme.type_scale.body, Weight::Regular, false, Role::TextLo),
        ));
    }
    v.child(icons)
}

fn label_style(theme: &Theme, role: Role) -> TextStyle {
    text_style(theme.type_scale.body, Weight::Semibold, false, role)
}

/// Gives every row's label the width of the widest one, never under the
/// number column nor over [`MAX_NAME_W`], so the icons line up down the list.
pub fn align_labels(
    theme: &Theme,
    list: &mut View,
    ids: &[u64],
    measure: &mut dyn FnMut(&str, &TextStyle) -> f32,
) {
    let style = label_style(theme, Role::TextHi);
    let labels: Vec<Key> = ids.iter().map(|&id| label_key(id)).collect();
    let column = list
        .children
        .iter()
        .flat_map(|row| &row.children)
        .filter(|part| labels.contains(&part.key))
        .filter_map(|part| match &part.kind {
            ViewKind::Text { text, .. } if text.chars().count() > 2 => {
                Some(measure(text, &style).ceil())
            }
            _ => None,
        })
        .fold(NUMBER_W, f32::max);
    let column = column.min(MAX_NAME_W);
    for part in list.children.iter_mut().flat_map(|row| &mut row.children) {
        if labels.contains(&part.key) {
            part.style.size.width = taffy::Dimension::length(column);
        }
    }
}

/// The label of the row of workspace `id`.
#[must_use]
pub fn label_key(id: u64) -> Key {
    Key::indexed("ws-row-label", id)
}

/// The name, or the index alone when the workspace has no name.
fn label_of(row: &Row) -> String {
    if row.named {
        row.text.clone()
    } else {
        row.idx.to_string()
    }
}

/// A window's icon, `size` square: the `.desktop` icon named `icon`, or the
/// fallback tinted TextLo, as the Activity rows draw it.
pub(super) fn window_icon(key: Key, icon: Option<&str>, size: f32) -> View {
    let (icon, tint) = match icon.and_then(IconKey::desktop_icon) {
        Some(icon) => (icon, None),
        None => (IconKey::Semantic(FALLBACK_ICON), Some(Role::TextLo)),
    };
    View::new(
        key,
        ViewKind::Icon {
            key: icon,
            tint,
            size,
        },
    )
    .size(size, size)
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use celestina_paint::TextStyle;
    use celestina_ui::Tree;

    use super::*;

    fn row(id: u64, idx: u8, name: Option<&str>, active: bool) -> Row {
        Row {
            id,
            text: name.map_or_else(|| copy::workspace_number(idx), str::to_owned),
            idx,
            named: name.is_some(),
            active,
            columns: 0,
        }
    }

    fn win(id: u64, ws: u64, pos: Option<(u16, u16)>, icon: Option<&str>) -> Window {
        Window {
            id,
            workspace_id: Some(ws),
            icon: icon.map(str::to_owned),
            column: pos.map(|p| p.0),
            row: pos.map(|p| p.1),
            ..Default::default()
        }
    }

    fn find(v: &View, key: &Key) -> Option<View> {
        if v.key == *key {
            return Some(v.clone());
        }
        v.children.iter().find_map(|c| find(c, key))
    }

    fn icon_ids(v: &View, ws: u64) -> Vec<u64> {
        let Some(icons) = find(v, &Key::indexed("ws-row-icons", ws)) else {
            return Vec::new();
        };
        icons
            .children
            .iter()
            .filter(|c| matches!(c.kind, ViewKind::Icon { .. }))
            .map(|c| {
                (0..100)
                    .find(|id| c.key == Key::indexed("ws-icon", *id))
                    .unwrap_or(0)
            })
            .collect()
    }

    fn text_of(v: &View) -> Option<(String, TextStyle)> {
        match &v.kind {
            ViewKind::Text { text, style, .. } => Some((text.clone(), *style)),
            _ => None,
        }
    }

    #[test]
    fn short_labels_named_or_not_share_the_number_column() {
        let rows = [
            row(3, 3, Some("3"), false),
            row(7, 7, None, false),
            row(9, 8, Some("Code"), false),
        ];
        let v = workspaces_view(&Theme::dark(), &rows, &[], None);
        let width = |id: u64| {
            find(&v, &Key::indexed("ws-row-label", id))
                .map(|l| l.style.size.width)
                .expect("label")
        };
        let column = taffy::Dimension::length(NUMBER_W);
        assert_eq!(width(3), column, "a named number takes the column");
        assert_eq!(width(7), column, "an unnamed index takes the column");
        assert_ne!(width(9), column, "a longer name keeps its own width");
    }

    #[test]
    fn one_row_per_workspace_in_niris_order_40_tall() {
        let theme = Theme::dark();
        let rows = [
            row(7, 1, None, false),
            row(3, 2, Some("web"), true),
            row(9, 3, None, false),
        ];
        let v = workspaces_view(&theme, &rows, &[], None);
        let keys: Vec<Key> = v.children.iter().map(|c| c.key).collect();
        assert_eq!(
            keys,
            [
                crate::sheet::subtitle::row_key(),
                row_key(7),
                row_key(3),
                row_key(9)
            ]
        );
        let mut tree = Tree::new(false, &theme);
        tree.apply(v, Instant::now());
        tree.layout_measured((LIST_W, 560.0), |s: &str, _: &TextStyle, _| {
            (7.0 * s.chars().count() as f32, 16.0)
        });
        let rect = |k| tree.rect(tree.node_by_key(k).expect("node"));
        let root = rect(list_key());
        assert_eq!(root.w, 240.0);
        assert_eq!(root.h, list_size(&Theme::dark(), 3).1);
        let sub = rect(crate::sheet::subtitle::row_key());
        assert_eq!((sub.y, sub.h), (4.0, SUBTITLE_H));
        assert_eq!(rect(row_key(7)).y, sub.y + sub.h + ROW_GAP);
        for id in [7, 3, 9] {
            let r = rect(row_key(id));
            assert_eq!((r.w, r.h), (224.0, 40.0), "row {id}");
        }
        // A number takes 18 px, the name its own width.
        assert_eq!(rect(Key::indexed("ws-row-label", 7)).w, 18.0);
        assert_eq!(rect(Key::indexed("ws-row-label", 3)).w, 21.0);
        let row_view = find(&workspaces_view(&theme, &rows, &[], None), &row_key(7)).expect("row");
        assert!(row_view.interactive && row_view.focusable);
        assert_eq!(
            text_of(&row_view.children[0]).map(|t| t.0),
            Some("1".into())
        );
    }

    #[test]
    fn icons_follow_the_column_order_and_floating_windows_come_last() {
        let windows = [
            win(5, 1, None, None),
            win(4, 1, Some((2, 1)), Some("kitty")),
            win(3, 1, Some((1, 2)), None),
            win(2, 1, Some((1, 1)), None),
            win(1, 1, None, None),
            win(9, 2, Some((1, 1)), None),
        ];
        let theme = Theme::dark();
        let v = workspaces_view(&theme, &[row(1, 1, None, false)], &windows, None);
        assert_eq!(icon_ids(&v, 1), [2, 3, 4, 1, 5]);
        let icon = |id| find(&v, &Key::indexed("ws-icon", id)).expect("icon").kind;
        assert!(matches!(
            icon(4),
            ViewKind::Icon { key: IconKey::Theme(_), tint: None, size } if size == 20.0
        ));
        assert!(matches!(
            icon(2),
            ViewKind::Icon {
                key: IconKey::Semantic("app-window"),
                tint: Some(Role::TextLo),
                ..
            }
        ));
    }

    #[test]
    fn more_than_six_windows_show_six_icons_and_plus_n() {
        let windows: Vec<Window> = (1..=11)
            .map(|i| win(i, 1, Some((i as u16, 1)), None))
            .collect();
        let theme = Theme::dark();
        let v = workspaces_view(&theme, &[row(1, 1, None, false)], &windows, None);
        assert_eq!(icon_ids(&v, 1), (1..=6).collect::<Vec<u64>>());
        let more = find(&v, &Key::indexed("ws-row-more", 1)).expect("+N");
        let (text, style) = text_of(&more).expect("text");
        assert_eq!((text.as_str(), style.role), ("+5", Role::TextLo));
        // Exactly six windows: no `+N`.
        let v = workspaces_view(&theme, &[row(1, 1, None, false)], &windows[..6], None);
        assert!(find(&v, &Key::indexed("ws-row-more", 1)).is_none());
    }

    #[test]
    fn a_long_name_is_cut_and_never_pushes_the_icons_out() {
        let theme = Theme::dark();
        let mut long = row(1, 1, None, false);
        long.named = true;
        long.text = "a very long workspace name indeed".to_owned();
        let windows = [win(1, 1, Some((1, 1)), None)];
        let v = workspaces_view(&theme, &[long], &windows, None);
        let label = find(&v, &Key::indexed("ws-row-label", 1)).expect("label");
        let (text, _) = text_of(&label).expect("text");
        assert_eq!(text.chars().count(), MAX_NAME_GRAPHEMES);
        assert!(text.ends_with('\u{2026}'));
        assert_eq!(
            label.style.max_size.width,
            taffy::LengthPercentageAuto::length(MAX_NAME_W)
        );
        assert!(find(&v, &Key::indexed("ws-row-icons", 1)).is_some());
    }

    #[test]
    fn an_empty_workspace_says_vacio_in_the_faint_role() {
        let theme = Theme::dark();
        let windows = [win(1, 2, Some((1, 1)), None)];
        let v = workspaces_view(
            &theme,
            &[row(1, 1, None, false), row(2, 2, None, false)],
            &windows,
            None,
        );
        let (text, style) =
            text_of(&find(&v, &Key::indexed("ws-row-empty", 1)).expect("empty")).expect("text");
        assert_eq!(
            (text.as_str(), style.role),
            (copy::WORKSPACE_EMPTY, Role::TextFaint)
        );
        assert!(find(&v, &Key::indexed("ws-row-empty", 2)).is_none());
        assert!(find(&v, &Key::indexed("ws-row-icons", 1)).is_none());
    }

    #[test]
    fn the_current_row_has_the_accent_soft_fill_border_and_label() {
        let theme = Theme::dark();
        let rows = [row(1, 1, None, false), row(2, 2, None, true)];
        let v = workspaces_view(&theme, &rows, &[], None);
        let current = find(&v, &row_key(2)).expect("row");
        assert!(matches!(
            current.kind,
            ViewKind::Box {
                fill: Some(Role::SelectedWash),
                stroke: None,
                radius,
                ..
            } if radius == theme.radius_button
        ));
        let mark = find(&current, &Key::indexed("ws-row-mark", 2)).expect("mark");
        assert!(find(&mark, &selection::bar_key(mark.key)).is_some());
        let label = text_of(&current.children[0]).expect("label");
        assert_eq!(
            (label.0.as_str(), label.1.role, label.1.weight),
            ("2", Role::TextHi, Weight::Semibold)
        );
        let other = find(&v, &row_key(1)).expect("row");
        assert!(matches!(
            other.kind,
            ViewKind::Box {
                fill: None,
                stroke: None,
                ..
            }
        ));
        let label = text_of(&other.children[0]).expect("label");
        assert_eq!(label.1.role, Role::TextLo);
    }

    // ---- the unfolded row (CEL-D-027) ----

    use celestina_paint::PixmapId;

    use crate::sheet::{mission::Shot, spread::spread};

    fn mwin(id: u64, size: (i32, i32), focused: bool) -> MissionWindow {
        MissionWindow {
            id,
            title: format!("window {id}"),
            icon: None,
            focused,
            size,
        }
    }

    fn six_rows() -> Vec<Row> {
        (1..=6).map(|i| row(i, i as u8, None, i == 1)).collect()
    }

    /// Six rows with row 1 open on `windows`, its box `box_h` tall.
    fn open_view(
        windows: &[MissionWindow],
        box_h: f32,
        hovered: Option<u64>,
        shots: &Shots,
    ) -> View {
        let sizes: Vec<(u64, (i32, i32))> = windows.iter().map(|w| (w.id, w.size)).collect();
        let places = spread(&sizes, (CARD_W, CARD_H)).places;
        let titles: Vec<String> = places
            .iter()
            .filter_map(|p| windows.iter().find(|w| w.id == p.window))
            .map(|w| w.title.clone())
            .collect();
        let open = Unfolded {
            workspace: 1,
            count: windows.len(),
            windows,
            places: &places,
            titles: &titles,
            box_h,
            content: (1.0, 0.0),
            hovered,
            shots,
        };
        workspaces_view(&Theme::dark(), &six_rows(), &[], Some(&open))
    }

    fn three() -> Vec<MissionWindow> {
        vec![
            mwin(10, (1600, 1000), true),
            mwin(11, (800, 1000), false),
            mwin(12, (1200, 700), false),
        ]
    }

    fn rect_in(tree: &Tree, key: Key) -> celestina_paint::Rect {
        tree.rect(tree.node_by_key(key).expect("node"))
    }

    fn laid_out(v: View) -> Tree {
        let mut tree = Tree::new(false, &Theme::dark());
        tree.apply(v, Instant::now());
        tree.layout_measured((780.0, 2000.0), |s: &str, _: &TextStyle, _| {
            (7.0 * s.chars().count() as f32, 16.0)
        });
        tree
    }

    fn paint_of(v: &View) -> (Option<Role>, Option<Role>, f32, f32) {
        match v.kind {
            ViewKind::Box {
                fill,
                stroke,
                stroke_width,
                radius,
                ..
            } => (fill, stroke, stroke_width, radius),
            ref other => panic!("not a box: {other:?}"),
        }
    }

    fn sized(v: &View, w: f32, h: f32) -> bool {
        v.style.size.width == taffy::Dimension::length(w)
            && v.style.size.height == taffy::Dimension::length(h)
    }

    #[test]
    fn without_an_open_row_the_list_is_todays() {
        let theme = Theme::dark();
        let rows = six_rows();
        let v = workspaces_view(&theme, &rows, &[], None);
        assert!(sized(&v, LIST_W, 0.0) || v.style.size.width == taffy::Dimension::length(LIST_W));
        assert!(find(&v, &item_key(1)).is_none() && find(&v, &card_key(1)).is_none());
        let keys: Vec<Key> = v.children.iter().skip(1).map(|c| c.key).collect();
        let want: Vec<Key> = rows.iter().map(|r| row_key(r.id)).collect();
        assert_eq!(keys, want, "the rows are the list's own children");
    }

    #[test]
    fn an_open_row_widens_the_list_and_counts_its_windows() {
        let theme = Theme::dark();
        let v = open_view(&three(), 330.0, None, &Shots::new());
        let tree = laid_out(v);
        let root = rect_in(&tree, list_key());
        assert_eq!((root.w, root.h), (780.0, 638.0));
        let header = rect_in(&tree, row_key(1));
        let card = rect_in(&tree, card_key(1));
        assert_eq!(
            (card.y, card.w, card.h),
            (header.y + Theme::dark().row_height + CARD_GAP, 764.0, 330.0)
        );
        let v = open_view(&three(), 330.0, None, &Shots::new());
        let count = find(&v, &count_key(1)).expect("count");
        let (text, style) = text_of(&count).expect("text");
        assert_eq!(text, copy::window_count(3));
        assert_eq!(
            (style.size, style.role, style.weight, style.tabular),
            (
                theme.type_scale.caption,
                Role::TextLo,
                Weight::Regular,
                true
            )
        );
        for other in 2..=6 {
            assert!(find(&v, &count_key(other)).is_none());
        }
        assert_eq!(
            paint_of(&find(&v, &card_key(1)).expect("card")),
            (Some(Role::ControlFill), None, 1.0, theme.radius_md)
        );
        assert!(find(&v, &card_key(1)).expect("card").clip);
        // The count sits at the header's end, after the icons.
        let count_rect = rect_in(&tree, count_key(1));
        assert!((count_rect.x + count_rect.w) > header.x + header.w - 20.0);
        // The item of an open row is its header and its card.
        let item = find(&v, &item_key(1)).expect("item");
        let keys: Vec<Key> = item.children.iter().map(|c| c.key).collect();
        assert_eq!(keys, [row_key(1), card_key(1)]);
    }

    #[test]
    fn the_width_follows_the_card() {
        assert_eq!(list_size_with(&Theme::dark(), 6, Some(165.0)).0, 510.0);
        assert_eq!(list_size_with(&Theme::dark(), 6, Some(0.0)).0, 240.0);
        assert_eq!(
            list_size_with(&Theme::dark(), 6, Some(330.0)),
            (780.0, 638.0)
        );
        assert_eq!(
            list_size_with(&Theme::dark(), 6, None),
            list_size(&Theme::dark(), 6)
        );
        assert!(list_size_with(&Theme::dark(), 6, Some(360.0)).0 > 780.0);
    }

    #[test]
    fn a_picture_waits_with_its_icon_then_shows_its_shot() {
        let theme = Theme::dark();
        let windows = three();
        let v = open_view(&windows, 330.0, None, &Shots::new());
        let sizes: Vec<(u64, (i32, i32))> = windows.iter().map(|w| (w.id, w.size)).collect();
        let places = spread(&sizes, (CARD_W, CARD_H)).places;
        let place = places[1];
        let picture = find(&v, &picture_key(11)).expect("picture");
        assert!(sized(&picture, place.rect.w, place.rect.h));
        assert_eq!(
            paint_of(&picture),
            (Some(Role::ControlFill), None, 1.0, theme.radius_sm)
        );
        assert_eq!(picture.children.len(), 1);
        assert!(matches!(
            picture.children[0].kind,
            ViewKind::Icon { size, .. } if size == 24.0
        ));
        assert!(find(&v, &shot_key(11)).is_none());

        let shots = Shots::from([(
            11,
            Shot {
                id: PixmapId(7),
                size: (640, 512),
            },
        )]);
        let v = open_view(&windows, 330.0, None, &shots);
        let picture = find(&v, &picture_key(11)).expect("picture");
        let keys: Vec<Key> = picture.children.iter().map(|c| c.key).collect();
        assert_eq!(
            keys,
            [
                Key::indexed("ws-pic-icon", 11),
                shot_key(11),
                shot_over_key(11)
            ]
        );
        for key in [shot_key(11), shot_over_key(11)] {
            let n = find(&v, &key).expect("node");
            assert!(sized(&n, place.rect.w, place.rect.h));
            assert_eq!(n.style.position, taffy::Position::Absolute);
            assert!(n.at_once && !n.interactive && !n.focusable);
        }
        assert!(matches!(
            find(&v, &shot_key(11)).expect("shot").kind,
            ViewKind::Picture { id: PixmapId(7), size: (640, 512), radius } if radius == theme.radius_sm
        ));
    }

    #[test]
    fn a_tile_is_a_focusable_column_at_its_place() {
        let theme = Theme::dark();
        let windows = three();
        let v = open_view(&windows, 330.0, None, &Shots::new());
        let sizes: Vec<(u64, (i32, i32))> = windows.iter().map(|w| (w.id, w.size)).collect();
        let place = spread(&sizes, (CARD_W, CARD_H)).places[0];
        let tile = find(&v, &tile_key(10)).expect("tile");
        assert!(tile.interactive && tile.focusable);
        assert_eq!(tile.style.position, taffy::Position::Absolute);
        assert_eq!(
            tile.style.inset.left,
            taffy::LengthPercentageAuto::length(place.rect.x)
        );
        assert_eq!(
            tile.style.inset.top,
            taffy::LengthPercentageAuto::length(place.rect.y)
        );
        assert_eq!(
            tile.style.size.width,
            taffy::Dimension::length(place.rect.w)
        );
        assert_eq!(paint_of(&tile).3, theme.radius_sm);
        let content = find(&v, &card_content_key(1)).expect("content");
        assert!(sized(&content, CARD_W, CARD_H));
        assert_eq!(content.style.position, taffy::Position::Absolute);
    }

    #[test]
    fn the_focused_picture_is_outlined_and_the_hovered_one_lightens() {
        let theme = Theme::dark();
        let v = open_view(&three(), 330.0, Some(11), &Shots::new());
        assert_eq!(
            paint_of(&find(&v, &picture_key(10)).expect("focused")),
            (
                Some(Role::ControlFill),
                Some(Role::Accent),
                1.5,
                theme.radius_sm
            )
        );
        assert_eq!(
            paint_of(&find(&v, &picture_key(11)).expect("hovered")),
            (Some(Role::ControlHover), None, 1.0, theme.radius_sm)
        );
        assert_eq!(
            paint_of(&find(&v, &picture_key(12)).expect("plain")).0,
            Some(Role::ControlFill)
        );
        let shots = Shots::from([(
            11,
            Shot {
                id: PixmapId(7),
                size: (8, 8),
            },
        )]);
        let v = open_view(&three(), 330.0, Some(11), &shots);
        assert_eq!(
            paint_of(&find(&v, &shot_over_key(11)).expect("over")),
            (Some(Role::ControlFill), None, 1.0, theme.radius_sm)
        );
    }

    #[test]
    fn a_pill_holds_the_icon_and_the_title_under_the_picture() {
        let theme = Theme::dark();
        let v = open_view(&three(), 330.0, None, &Shots::new());
        let tree = laid_out(v.clone());
        let picture = rect_in(&tree, picture_key(11));
        let pill = rect_in(&tree, pill_key(11));
        assert_eq!(pill.h, PILL_H);
        assert_eq!(pill.y, picture.y + picture.h + PILL_GAP);
        assert!(pill.w <= picture.w + 0.01);
        assert!(
            (pill.x + pill.w / 2.0 - (picture.x + picture.w / 2.0)).abs() <= 1.0,
            "{pill:?} {picture:?}"
        );
        let node = find(&v, &pill_key(11)).expect("pill");
        assert_eq!(
            paint_of(&node),
            (Some(Role::Scrim), None, 1.0, theme.radius_sm)
        );
        assert_eq!(
            node.style.max_size.width,
            taffy::LengthPercentageAuto::length(picture.w)
        );
        assert_eq!(
            node.style.padding.left,
            taffy::LengthPercentage::length(PILL_PAD)
        );
        assert_eq!(
            node.style.gap.width,
            taffy::LengthPercentage::length(PILL_ICON_GAP)
        );
        let (text, style) = text_of(&find(&v, &pill_title_key(11)).expect("title")).expect("text");
        assert_eq!(text, "window 11");
        assert_eq!(
            (style.size, style.weight, style.role),
            (
                theme.type_scale.row_secondary,
                Weight::Regular,
                Role::TextHi
            )
        );
        assert!(matches!(
            node.children[0].kind,
            ViewKind::Icon { size, .. } if size == PILL_ICON
        ));
    }

    #[test]
    fn the_count_says_the_real_total_past_twelve() {
        let windows: Vec<MissionWindow> = (1..=13).map(|i| mwin(i, (1600, 1000), i == 1)).collect();
        let sizes: Vec<(u64, (i32, i32))> = windows.iter().map(|w| (w.id, w.size)).collect();
        let places = spread(&sizes, (CARD_W, CARD_H)).places;
        assert_eq!(places.len(), 12);
        let titles: Vec<String> = places.iter().map(|p| format!("t{}", p.window)).collect();
        let open = Unfolded {
            workspace: 1,
            count: 13,
            windows: &windows,
            places: &places,
            titles: &titles,
            box_h: 330.0,
            content: (1.0, 0.0),
            hovered: None,
            shots: &Shots::new(),
        };
        let v = workspaces_view(&Theme::dark(), &six_rows(), &[], Some(&open));
        let tiles = find(&v, &card_content_key(1))
            .expect("content")
            .children
            .len();
        assert_eq!(tiles, 12);
        let (text, _) = text_of(&find(&v, &count_key(1)).expect("count")).expect("text");
        assert_eq!(text, copy::window_count(13));
    }

    #[test]
    fn the_item_origin_is_where_the_laid_out_item_is() {
        let tree = laid_out(open_view(&three(), 330.0, None, &Shots::new()));
        // The rows above the open one carry no card; here it is the first.
        let item = rect_in(&tree, item_key(1));
        assert_eq!((item.x, item.y), item_origin(&Theme::dark(), 0));
        let tree = laid_out(workspaces_view(&Theme::dark(), &six_rows(), &[], None));
        for pos in 0..6 {
            let row = rect_in(&tree, row_key(pos as u64 + 1));
            assert_eq!(
                (row.x, row.y),
                item_origin(&Theme::dark(), pos),
                "row {pos}"
            );
        }
    }

    #[test]
    fn a_named_row_gives_every_label_its_column() {
        let theme = Theme::dark();
        let rows = [row(1, 1, None, false), row(2, 2, Some("web"), false)];
        let ids = [1, 2];
        let width = |v: &View, id| find(v, &label_key(id)).expect("label").style.size.width;
        let mut list = workspaces_view(&theme, &rows, &[], None);
        align_labels(&theme, &mut list, &ids, &mut |_, _| 30.4);
        assert_eq!(width(&list, 1), taffy::Dimension::length(31.0));
        assert_eq!(width(&list, 2), taffy::Dimension::length(31.0));
        let mut list = workspaces_view(&theme, &rows, &[], None);
        align_labels(&theme, &mut list, &ids, &mut |_, _| 300.0);
        assert_eq!(width(&list, 1), taffy::Dimension::length(MAX_NAME_W));
    }
}
