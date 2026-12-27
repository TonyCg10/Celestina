//! The page of a tab with no document: the suite's empty state with the lead,
//! the two verbs, a refusal when a file was not opened, and the recent
//! documents below (spec "Pages and states").

use std::path::{Path, PathBuf};

use celestina_app::{
    controls::{button_with_icon, card, row, section_label, ButtonKind, RowState},
    scroll_area, ScrollState, ViewCx,
};
use celestina_app_pieces::{state, State, STATE_TILE};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::control;
use celestina_ui::{view, Align, Justify, Key, View};

use crate::copy;

/// The rows shown before the list scrolls. Token candidate.
const ROWS_SHOWN: f32 = 8.0;
/// The icon of a recent row, and of the page's tile.
const ROW_ICON: f32 = 16.0;
/// The most of a row's width the name takes; the folder has the rest.
const NAME_SHARE: f32 = 0.6;
/// A line of text against its size, to leave the list its room.
const LINE: f32 = 1.5;

pub fn open_key() -> Key {
    Key::named("grafita-start-open")
}

pub fn new_key() -> Key {
    Key::named("grafita-start-new")
}

pub fn recent_key(index: usize) -> Key {
    Key::indexed("grafita-start-recent", index as u64)
}

/// The scroll area of the recent rows.
pub fn list_key() -> Key {
    Key::named("grafita-start-list")
}

/// The recent document of the row keyed `key`, among `recents`.
pub fn recent_of(key: Key, recents: &[PathBuf]) -> Option<&Path> {
    recents
        .iter()
        .enumerate()
        .find(|(at, _)| recent_key(*at) == key)
        .map(|(_, path)| path.as_path())
}

fn style(size: f32, weight: Weight, role: Role) -> TextStyle {
    TextStyle {
        size,
        weight,
        tabular: false,
        role,
    }
}

/// The page: the state with its two verbs, the recents below it. `refusal` is
/// the core's words for the file that did not open; `scroll` is the list's.
pub fn view(
    cx: &ViewCx<'_>,
    recents: &[PathBuf],
    refusal: Option<&str>,
    scroll: &ScrollState,
) -> View {
    let theme = cx.theme;
    let verbs = view::row(Key::named("grafita-start-actions"))
        .gap(theme.spacing.sm)
        .child(button_with_icon(
            open_key(),
            "folder-open",
            copy::OPEN_FILE,
            ButtonKind::Main,
            true,
            cx,
        ))
        .child(button_with_icon(
            new_key(),
            "file-plus",
            copy::NEW_DOCUMENT,
            ButtonKind::Normal,
            true,
            cx,
        ));
    let mut action = view::col(Key::named("grafita-start-action"))
        .gap(theme.spacing.sm)
        .align(Align::Center)
        .child(verbs);
    if let Some(refusal) = refusal {
        action = action.child(
            view::text(
                Key::named("grafita-start-refusal"),
                refusal,
                style(theme.type_scale.body, Weight::Regular, Role::Danger),
            )
            .wrap()
            .max_width(control::DIALOG_WIDTH),
        );
    }
    let width = card_width(cx);
    let spec = State {
        icon: "file-text",
        busy: false,
        phrase: copy::NO_DOCUMENT,
        explanation: Some(copy::LEAD),
        action: Some(action),
    };
    let mut block = state("grafita-start", spec, cx).width(width);
    // The page centres the block and the recents together.
    block.style.flex_grow = 0.0;
    let pad = taffy::LengthPercentage::length(theme.spacing.sm);
    block.style.padding.top = pad;
    block.style.padding.bottom = pad;
    let body = body_height(cx);
    let room = body - around_list(cx, refusal.is_some());
    // A window too low for one row under the state scrolls as a whole.
    let whole = !recents.is_empty() && room < theme.metrics.window_row;
    let below = (!recents.is_empty()).then(|| {
        let list = (!whole).then_some((room, scroll));
        recent_card(cx, recents, list)
    });
    let page = view::col(Key::named("grafita-start"))
        .width(cx.size.0)
        .align(Align::Center)
        .justify(Justify::Center)
        .gap(theme.spacing.md)
        .child(block)
        .children(below);
    if whole {
        scroll_area(list_key(), scroll, body, page)
    } else {
        page.height(body)
    }
}

/// The window under the top bar: the page has no status line.
fn body_height(cx: &ViewCx<'_>) -> f32 {
    (cx.size.1 - cx.theme.metrics.title_band).max(0.0)
}

/// The name and the folder of a recent row.
fn parts(path: &Path) -> (String, String) {
    let name = path
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let folder = path
        .parent()
        .map_or_else(String::new, |p| p.display().to_string());
    (name, folder)
}

/// As wide as a welcome block, and never wider than the page.
fn card_width(cx: &ViewCx<'_>) -> f32 {
    let block = if cx.size.0 >= control::WELCOME_WIDE_FROM {
        control::WELCOME_WIDTH_WIDE
    } else {
        control::WELCOME_WIDTH
    };
    block.min((cx.size.0 - 2.0 * cx.theme.spacing.lg).max(0.0))
}

/// What the page takes around the list: the state block, the label, the
/// card's inset and the margin under it. A low window shows fewer rows.
fn around_list(cx: &ViewCx<'_>, refused: bool) -> f32 {
    let theme = cx.theme;
    let scale = &theme.type_scale;
    let line = |size: f32| size * LINE * cx.text_scale;
    let block = STATE_TILE
        + line(scale.row_title)
        + line(scale.row_secondary)
        + theme.metrics.button
        + 5.0 * theme.spacing.sm;
    let refusal = if refused {
        line(scale.body) + theme.spacing.sm
    } else {
        0.0
    };
    let card = line(scale.mini)
        + control::SECTION_LABEL_GAP_BELOW
        + theme.spacing.xs
        + 2.0 * theme.metrics.plate_padding;
    block + refusal + theme.spacing.md + card + theme.metrics.window_margin
}

fn recent_row(cx: &ViewCx<'_>, at: usize, path: &Path) -> View {
    let scale = &cx.theme.type_scale;
    let (name, folder) = parts(path);
    let mut name = view::text(
        Key::named("name"),
        &name,
        style(scale.body, Weight::Regular, Role::TextHi),
    )
    .elide_middle()
    .shrink(0.0)
    .min_width(0.0);
    name.style.max_size.width = taffy::LengthPercentageAuto::percent(NAME_SHARE);
    let folder = view::text(
        Key::named("folder"),
        &folder,
        style(scale.caption, Weight::Mono, Role::TextFaint),
    )
    .elide_middle()
    .grow()
    .min_width(0.0);
    let icon = view::icon(Key::named("icon"), "file-text", ROW_ICON)
        .tint(Role::TextLo)
        .shrink(0.0);
    row(
        recent_key(at),
        vec![icon, name, folder],
        RowState::Control,
        cx,
    )
    .clip()
}

/// The recents under their label. `list` is the room for the rows and their
/// scroll; without it the card holds every row.
fn recent_card(cx: &ViewCx<'_>, recents: &[PathBuf], list: Option<(f32, &ScrollState)>) -> View {
    let rows: Vec<View> = recents
        .iter()
        .enumerate()
        .map(|(at, path)| recent_row(cx, at, path))
        .collect();
    let row_height = cx.theme.metrics.window_row;
    let all = rows.len() as f32 * row_height;
    let mut held = view::col(Key::named("grafita-start-rows")).children(rows);
    if let Some((room, scroll)) = list {
        // Eight rows, or what a low window leaves.
        let viewport = (ROWS_SHOWN * row_height).min(room).min(all);
        held = scroll_area(list_key(), scroll, viewport, held);
    }
    view::col(Key::named("grafita-start-recents"))
        .width(card_width(cx))
        .gap(cx.theme.spacing.xs)
        .child(section_label(
            Key::named("grafita-start-recents-label"),
            copy::RECENTS,
            cx,
        ))
        .child(card(Key::named("grafita-start-card"), vec![held], cx))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use celestina_app::{
        controls::testing::{laid_out, rect_of},
        ScrollState,
    };
    use celestina_paint::IconKey;
    use celestina_tokens::generated::spacing;
    use celestina_ui::{Key, View, ViewKind};

    use crate::{app::Grafita, window_tests};

    #[test]
    fn a_long_folder_is_cut_inside_the_card() {
        let deep = "/mnt/samsungT7/JUEGOS/Grand Theft Auto 6/larp/mods/scripts/copias/antiguas/ui";
        let recents = vec![PathBuf::from(format!("{deep}/options.ini"))];
        let view = window_tests::surface_view(window_tests::WIDE, |cx| {
            super::view(cx, &recents, None, &ScrollState::new())
        });
        let tree = laid_out(view, window_tests::WIDE);
        let card = rect_of(&tree, Key::named("grafita-start-card"));
        let row = rect_of(&tree, super::recent_key(0));
        let folder = tree.rect(tree.node_by_key(Key::named("folder")).unwrap_or_default());
        assert!(
            card.w <= celestina_tokens::generated::control::WELCOME_WIDTH_WIDE,
            "{card:?}"
        );
        assert!(folder.x + folder.w <= row.x + row.w, "{folder:?} {row:?}");
        assert!(row.x + row.w <= card.x + card.w, "{row:?} {card:?}");
    }

    fn card_of(recents: &[PathBuf], size: (f32, f32)) -> (View, celestina_ui::Tree) {
        let view = window_tests::surface_view(size, |cx| {
            super::view(cx, recents, None, &ScrollState::new())
        });
        (view.clone(), laid_out(view, size))
    }

    #[test]
    fn the_card_is_the_welcome_block_wide() {
        let short = vec![PathBuf::from("/home/ana/notas.md")];
        let (_, tree) = card_of(&short, window_tests::WIDE);
        let block = rect_of(&tree, Key::named("grafita-start/state"));
        let card = rect_of(&tree, Key::named("grafita-start-card"));
        assert_eq!(card.w, block.w);
        let (_, tree) = card_of(&short, (480.0, 640.0));
        let card = rect_of(&tree, Key::named("grafita-start-card"));
        assert!(card.w <= 480.0 - 2.0 * spacing::LG, "{card:?}");
    }

    /// Tall enough that the welcome block leaves room for eight rows.
    const TALL: (f32, f32) = (900.0, 1000.0);

    #[test]
    fn every_recent_is_listed_and_eight_rows_show() {
        let many: Vec<PathBuf> = (0..20)
            .map(|at| PathBuf::from(format!("/home/ana/nota-{at}.md")))
            .collect();
        let (view, tree) = card_of(&many, TALL);
        assert!(window_tests::find(&view, super::recent_key(19)).is_some());
        assert_eq!(
            super::recent_of(super::recent_key(19), &many),
            Some(many[19].as_path())
        );
        let list = rect_of(&tree, super::list_key());
        assert_eq!(list.h, 8.0 * spacing::ROW_HEIGHT);
        let (_, tree) = card_of(&many[..3], TALL);
        assert_eq!(
            rect_of(&tree, super::list_key()).h,
            3.0 * spacing::ROW_HEIGHT
        );
        let (_, tree) = card_of(&many, (480.0, 420.0));
        assert!(rect_of(&tree, super::list_key()).h < 8.0 * spacing::ROW_HEIGHT);
    }

    fn icon_of(view: &View) -> Option<IconKey> {
        view.children.iter().find_map(|child| match &child.kind {
            ViewKind::Icon { key, .. } => Some(key.clone()),
            _ => None,
        })
    }

    #[test]
    fn the_verbs_carry_their_glyphs() {
        let app = Grafita::new(Vec::new());
        let view = window_tests::window(&app, window_tests::WIDE);
        let open = window_tests::find(&view, super::open_key()).and_then(icon_of);
        let new = window_tests::find(&view, super::new_key()).and_then(icon_of);
        assert_eq!(open, Some(IconKey::Semantic("folder-open")));
        assert_eq!(new, Some(IconKey::Semantic("file-plus")));
    }
}
