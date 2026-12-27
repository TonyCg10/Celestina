//! Start screen of a tab with no document: state tile, lead, actions, refusal and a
//! recents card, centred (COH-2 T3). Window-high: eight rows, fewer when low.

use std::path::Path;

use celestina_app::{
    controls::{card, row, section_label, RowState},
    scroll_area, ScrollState, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::control;
use celestina_ui::{view, Align, Justify, Key, View};

use crate::{state, style, State, STATE_TILE};

/// The rows shown before the list scrolls. Token candidate.
const ROWS_SHOWN: f32 = 8.0;
/// The icon of a recent row.
const ROW_ICON: f32 = 16.0;
/// The most of a row's width the name takes; the folder has the rest.
const NAME_SHARE: f32 = 0.6;
/// A line of text against its size, to leave the list its room.
const LINE: f32 = 1.5;

pub struct Start<'a> {
    pub icon: &'static str,
    pub title: &'a str,
    pub lead: Option<&'a str>,
    /// The buttons, in one row.
    pub actions: Vec<View>,
    /// The core's words for a file that did not open.
    pub refusal: Option<&'a str>,
    pub recents: Option<Recents<'a>>,
}

pub struct Recents<'a> {
    pub label: &'a str,
    /// Rows from [`recent_row`], or the caller's own at `window_row` height.
    pub rows: Vec<View>,
    pub list_key: Key,
    pub scroll: &'a ScrollState,
}

/// The page: the state with its actions, the recents below it.
pub fn start(prefix: &'static str, spec: Start<'_>, cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let named = |name: &str| Key::named(&format!("{prefix}-{name}"));
    let mut action = view::col(named("action"))
        .gap(theme.spacing.sm)
        .align(Align::Center)
        .child(
            view::row(named("actions"))
                .gap(theme.spacing.sm)
                .children(spec.actions),
        );
    if let Some(refusal) = spec.refusal {
        action = action.child(
            view::text(
                named("refusal"),
                refusal,
                style(theme.type_scale.body, Weight::Regular, Role::Danger),
            )
            .wrap()
            .max_width(control::DIALOG_WIDTH),
        );
    }
    let width = card_width(cx);
    let block = State {
        icon: spec.icon,
        busy: false,
        phrase: spec.title,
        explanation: spec.lead,
        action: Some(action),
    };
    let mut block = state(prefix, block, cx).width(width);
    // The page centres the block and the recents together.
    block.style.flex_grow = 0.0;
    let pad = taffy::LengthPercentage::length(theme.spacing.sm);
    block.style.padding.top = pad;
    block.style.padding.bottom = pad;
    let body = (cx.size.1 - theme.metrics.title_band).max(0.0);
    let room = body - around_list(cx, spec.refusal.is_some());
    // A window too low for one row under the state scrolls as a whole.
    let whole = spec
        .recents
        .as_ref()
        .is_some_and(|r| !r.rows.is_empty() && room < theme.metrics.window_row);
    let scroll_key = spec.recents.as_ref().map(|r| (r.list_key, r.scroll));
    let below = spec
        .recents
        .filter(|r| !r.rows.is_empty())
        .map(|r| recent_card(prefix, cx, r, (!whole).then_some(room)));
    let mut page = view::col(Key::named(prefix))
        .width(cx.size.0)
        .align(Align::Center)
        .justify(Justify::Center)
        .gap(theme.spacing.md)
        .child(block)
        .children(below);
    if whole {
        // The recents card must not end on the window's rounded corner.
        page = page.child(
            view::col(Key::named(&format!("{prefix}-end"))).height(theme.metrics.window_margin),
        );
    }
    match scroll_key {
        Some((key, scroll)) if whole => scroll_area(key, scroll, body, page),
        _ => page.height(body),
    }
}

/// As wide as a welcome block, and never wider than the page.
fn card_width(cx: &ViewCx<'_>) -> f32 {
    let block = if cx.size.0 >= control::WELCOME_WIDE_FROM {
        control::WELCOME_WIDTH_WIDE
    } else {
        control::WELCOME_WIDTH
    };
    block.min((cx.size.0 - 2.0 * celestina_app::page::content_end(cx.theme)).max(0.0))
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

/// A recent document: icon, name, folder in mono.
pub fn recent_row(key: Key, path: &Path, cx: &ViewCx<'_>) -> View {
    let scale = &cx.theme.type_scale;
    let name = path
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let folder = path
        .parent()
        .map_or_else(String::new, |p| p.display().to_string());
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
    row(key, vec![icon, name, folder], RowState::Control, cx).clip()
}

/// The recents under their label. `room` is the space for the rows and their
/// scroll; without it the card holds every row.
fn recent_card(prefix: &str, cx: &ViewCx<'_>, recents: Recents<'_>, room: Option<f32>) -> View {
    let row_height = cx.theme.metrics.window_row;
    let all = recents.rows.len() as f32 * row_height;
    let mut held = view::col(Key::named(&format!("{prefix}-rows"))).children(recents.rows);
    if let Some(room) = room {
        // Eight rows, or what a low window leaves.
        let viewport = (ROWS_SHOWN * row_height).min(room).min(all);
        held = scroll_area(recents.list_key, recents.scroll, viewport, held);
    }
    view::col(Key::named(&format!("{prefix}-recents")))
        .width(card_width(cx))
        .gap(cx.theme.spacing.xs)
        .child(section_label(
            Key::named(&format!("{prefix}-recents-label")),
            recents.label,
            cx,
        ))
        .child(card(Key::named(&format!("{prefix}-card")), vec![held], cx))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::Instant;

    use celestina_app::controls::testing::{laid_out, rect_of};
    use celestina_app::controls::{button_with_icon, ButtonKind};
    use celestina_app::{ControlSurface, ScrollState, SurfaceLook, ViewCx};
    use celestina_paint::Theme;
    use celestina_tokens::generated::{control, spacing};
    use celestina_ui::{Key, Tree, View};

    use super::*;

    fn built_dark(size: (f32, f32), f: impl FnOnce(&ViewCx<'_>) -> View) -> View {
        let theme = Theme::dark();
        let tree = Tree::new(true, &theme);
        let look = SurfaceLook {
            theme: &theme,
            size,
            text_scale: 1.0,
            reduced_motion: true,
        };
        ControlSurface::new().build(&look, &tree, Instant::now(), f)
    }

    const WIDE: (f32, f32) = (900.0, 640.0);
    /// Tall enough that the state block leaves room for eight rows.
    const TALL: (f32, f32) = (900.0, 1000.0);

    fn recent_key(at: usize) -> Key {
        Key::indexed("t-recent", at as u64)
    }

    fn page(recents: &[PathBuf], size: (f32, f32)) -> (View, Tree) {
        let scroll = ScrollState::new();
        let view = built_dark(size, |cx: &ViewCx<'_>| {
            let rows = recents
                .iter()
                .enumerate()
                .map(|(at, p)| recent_row(recent_key(at), p, cx))
                .collect();
            let open = button_with_icon(
                Key::named("t-open"),
                "folder-open",
                "Open",
                ButtonKind::Main,
                true,
                cx,
            );
            let spec = Start {
                icon: "file-text",
                title: "No document",
                lead: Some("A lead."),
                actions: vec![open],
                refusal: None,
                recents: Some(Recents {
                    label: "Recent",
                    rows,
                    list_key: Key::named("t-list"),
                    scroll: &scroll,
                }),
            };
            start("t-start", spec, cx)
        });
        let tree = laid_out(view.clone(), size);
        (view, tree)
    }

    fn find(view: &View, key: Key) -> Option<&View> {
        if view.key == key {
            return Some(view);
        }
        view.children.iter().find_map(|c| find(c, key))
    }

    #[test]
    fn a_long_folder_is_cut_inside_the_card() {
        let deep = "/mnt/samsungT7/JUEGOS/Grand Theft Auto 6/larp/mods/scripts/copias/antiguas/ui";
        let recents = vec![PathBuf::from(format!("{deep}/options.ini"))];
        let (_, tree) = page(&recents, WIDE);
        let card = rect_of(&tree, Key::named("t-start-card"));
        let row = rect_of(&tree, recent_key(0));
        let folder = tree.rect(tree.node_by_key(Key::named("folder")).unwrap_or_default());
        assert!(card.w <= control::WELCOME_WIDTH_WIDE, "{card:?}");
        assert!(folder.x + folder.w <= row.x + row.w, "{folder:?} {row:?}");
        assert!(row.x + row.w <= card.x + card.w, "{row:?} {card:?}");
    }

    #[test]
    fn the_card_is_the_welcome_block_wide() {
        let short = vec![PathBuf::from("/home/ana/notas.md")];
        let (_, tree) = page(&short, WIDE);
        let block = rect_of(&tree, Key::named("t-start/state"));
        let card = rect_of(&tree, Key::named("t-start-card"));
        assert_eq!(card.w, block.w);
        let (_, tree) = page(&short, (480.0, 640.0));
        let card = rect_of(&tree, Key::named("t-start-card"));
        assert!(card.w <= 480.0 - 2.0 * spacing::LG, "{card:?}");
    }

    #[test]
    fn eight_rows_show_and_a_low_window_shows_fewer() {
        let many: Vec<PathBuf> = (0..20)
            .map(|at| PathBuf::from(format!("/home/ana/nota-{at}.md")))
            .collect();
        let (view, tree) = page(&many, TALL);
        assert!(find(&view, recent_key(19)).is_some());
        assert_eq!(
            rect_of(&tree, Key::named("t-list")).h,
            8.0 * spacing::ROW_HEIGHT
        );
        let (_, tree) = page(&many[..3], TALL);
        assert_eq!(
            rect_of(&tree, Key::named("t-list")).h,
            3.0 * spacing::ROW_HEIGHT
        );
        let (_, tree) = page(&many, (480.0, 420.0));
        assert!(rect_of(&tree, Key::named("t-list")).h < 8.0 * spacing::ROW_HEIGHT);
    }
}
