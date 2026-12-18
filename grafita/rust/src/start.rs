//! The page of a tab with no document: the lead, the two verbs, a refusal
//! when a file was not opened, and the recent documents (spec "Pages and
//! states").

use std::path::{Path, PathBuf};

use celestina_app::{
    controls::{button_with_icon, card, row, section_label, ButtonKind},
    scroll_area, ScrollState, ViewCx,
};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::{spacing, type_scale};
use celestina_ui::{fit_end, fit_middle, view, Key, View};
use taffy::{AlignItems, LengthPercentageAuto};

use crate::copy;

/// The recents card is as wide as its longest row between these. Token
/// candidates: the minimum is the spec's 420.
const CARD_MIN: f32 = 420.0;
const CARD_MAX: f32 = 600.0;
/// The rows shown before the list scrolls. Token candidate.
const ROWS_SHOWN: f32 = 8.0;
/// What the page takes around the list (top bar, padding, lead, verbs,
/// label, gaps, the card's inset), estimated: a low window shows fewer rows.
const AROUND_LIST: f32 = 250.0;
/// The icon of a recent row. Token candidate.
const ROW_ICON: f32 = 16.0;
/// A view has no text measure: a glyph of the name is estimated this wide,
/// in ems, and one of the mono folder is exactly this wide.
const GLYPH_EM: f32 = 0.6;
/// The name keeps at most this share of a row's text room; the folder
/// takes the rest.
const NAME_SHARE: f32 = 0.6;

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

fn text(key: &str, words: &str, size: f32, weight: Weight, role: Role) -> View {
    view::text(
        Key::named(key),
        words,
        TextStyle {
            size,
            weight,
            tabular: false,
            role,
        },
    )
}

/// The page, filling its parent and centring its content. `refusal` is the
/// core's words for the file that did not open; `scroll` is the list's.
pub fn view(
    cx: &ViewCx<'_>,
    recents: &[PathBuf],
    refusal: Option<&str>,
    scroll: &ScrollState,
) -> View {
    let lead = text(
        "grafita-start-lead",
        copy::LEAD,
        type_scale::ROW_TITLE,
        Weight::Regular,
        Role::TextLo,
    );
    let mut verbs = view::row(Key::named("grafita-start-verbs"))
        .gap(spacing::SM)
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
    verbs.style.align_items = AlignItems::CENTER;
    let mut page = view::col(Key::named("grafita-start"))
        .grow()
        .padding(spacing::LG)
        .gap(spacing::MD)
        .child(lead)
        .child(verbs);
    page.style.align_items = AlignItems::CENTER;
    page.style.justify_content = taffy::JustifyContent::CENTER;
    if let Some(refusal) = refusal {
        page = page.child(text(
            "grafita-start-refusal",
            refusal,
            type_scale::BODY,
            Weight::Regular,
            Role::Danger,
        ));
    }
    if !recents.is_empty() {
        page = page.child(recent_card(cx, recents, refusal.is_some(), scroll));
    }
    page
}

const NAME_GLYPH: f32 = GLYPH_EM * type_scale::BODY;
const FOLDER_GLYPH: f32 = GLYPH_EM * type_scale::CAPTION;
/// What a row takes besides its two texts: the card's inset, the row's
/// padding, the icon and two gaps.
const ROW_AROUND: f32 = 2.0 * (spacing::CARD_INSET + spacing::SM + spacing::MD) + ROW_ICON;

fn estimate(text: &str, glyph: f32) -> f32 {
    text.chars().count() as f32 * glyph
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

/// The name and the folder of a recent row cut to fit `room`: the name
/// from its end, and only below `NAME_SHARE` of the room when the folder
/// needs it; the folder from its middle, so its last folders stay.
fn fitted(name: &str, folder: &str, room: f32) -> (String, String) {
    let name_room = (room - estimate(folder, FOLDER_GLYPH)).max(room * NAME_SHARE);
    let name = fit_end(name, name_room, |n| estimate(n, NAME_GLYPH));
    let left = (room - estimate(&name, NAME_GLYPH)).max(0.0);
    let folder = fit_middle(folder, left, |f| estimate(f, FOLDER_GLYPH));
    (name, folder)
}

/// As wide as its longest row between `CARD_MIN` and `CARD_MAX`, and
/// never wider than the page.
fn card_width(window_width: f32, rows: &[(String, String)]) -> f32 {
    let longest = rows
        .iter()
        .map(|(name, folder)| {
            ROW_AROUND + estimate(name, NAME_GLYPH) + estimate(folder, FOLDER_GLYPH)
        })
        .fold(CARD_MIN, f32::max);
    longest
        .min(CARD_MAX)
        .min((window_width - 2.0 * spacing::LG).max(0.0))
}

fn recent_card(cx: &ViewCx<'_>, recents: &[PathBuf], refused: bool, scroll: &ScrollState) -> View {
    let texts: Vec<(String, String)> = recents.iter().map(|path| parts(path)).collect();
    let width = card_width(cx.size.0, &texts);
    let room = (width - ROW_AROUND).max(0.0);
    let rows: Vec<View> = texts
        .iter()
        .enumerate()
        .map(|(at, (name, folder))| {
            let (name, folder) = fitted(name, folder, room);
            let mut children = vec![
                view::icon(Key::named("icon"), "file-text", ROW_ICON).tint(Role::TextLo),
                text(
                    "name",
                    &name,
                    type_scale::BODY,
                    Weight::Regular,
                    Role::TextHi,
                ),
            ];
            let mut folder = view::text(
                Key::named("folder"),
                &folder,
                TextStyle {
                    size: type_scale::CAPTION,
                    weight: Weight::Mono,
                    tabular: false,
                    role: Role::TextFaint,
                },
            )
            .grow();
            folder.style.min_size.width = LengthPercentageAuto::length(0.0);
            children.push(folder);
            // The cut is an estimate; the clip keeps a wider face inside.
            let mut recent = row(recent_key(at), children, true, cx).clip();
            recent.style.align_items = AlignItems::CENTER;
            recent
        })
        .collect();
    // Eight rows, or what a low window leaves; each row is one list row
    // tall, and a refusal line takes about one.
    let around = AROUND_LIST + if refused { spacing::ROW_HEIGHT } else { 0.0 };
    let shown = (ROWS_SHOWN * spacing::ROW_HEIGHT)
        .min(cx.size.1 - around)
        .max(spacing::ROW_HEIGHT);
    let viewport = shown.min(rows.len() as f32 * spacing::ROW_HEIGHT);
    let list = scroll_area(
        list_key(),
        scroll,
        viewport,
        view::col(Key::named("grafita-start-rows")).children(rows),
    );
    view::col(Key::named("grafita-start-recents"))
        .width(width)
        .gap(spacing::XS)
        .child(section_label(
            Key::named("grafita-start-recents-label"),
            copy::RECENTS,
            cx,
        ))
        .child(card(Key::named("grafita-start-card"), vec![list], cx))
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
        let words = window_tests::words(&view);
        assert!(
            words
                .iter()
                .any(|w| w.contains('\u{2026}') && w.ends_with("/ui")),
            "{words:?}"
        );
        let tree = laid_out(view, window_tests::WIDE);
        let card = rect_of(&tree, Key::named("grafita-start-card"));
        let row = rect_of(&tree, super::recent_key(0));
        let folder = tree.rect(tree.node_by_key(Key::named("folder")).unwrap_or_default());
        assert!(card.w <= super::CARD_MAX, "{card:?}");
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
    fn the_card_widens_with_its_longest_row_up_to_600() {
        let short = vec![PathBuf::from("/home/ana/notas.md")];
        let (_, tree) = card_of(&short, window_tests::WIDE);
        assert_eq!(
            rect_of(&tree, Key::named("grafita-start-card")).w,
            super::CARD_MIN
        );
        let long = vec![PathBuf::from(
            "/home/ana/Documentos/Casa/Reforma/presupuesto-reforma-cocina-2026.ods",
        )];
        let (view, tree) = card_of(&long, window_tests::WIDE);
        let card = rect_of(&tree, Key::named("grafita-start-card"));
        assert!(
            card.w > super::CARD_MIN && card.w <= super::CARD_MAX,
            "{card:?}"
        );
        let words = window_tests::words(&view);
        assert!(
            words
                .iter()
                .any(|w| w == "presupuesto-reforma-cocina-2026.ods"),
            "{words:?}"
        );
        let (_, tree) = card_of(&long, (480.0, 640.0));
        let card = rect_of(&tree, Key::named("grafita-start-card"));
        assert!(card.w <= 480.0 - 2.0 * spacing::LG, "{card:?}");
    }

    #[test]
    fn every_recent_is_listed_and_eight_rows_show() {
        let many: Vec<PathBuf> = (0..20)
            .map(|at| PathBuf::from(format!("/home/ana/nota-{at}.md")))
            .collect();
        let (view, tree) = card_of(&many, window_tests::WIDE);
        assert!(window_tests::find(&view, super::recent_key(19)).is_some());
        assert_eq!(
            super::recent_of(super::recent_key(19), &many),
            Some(many[19].as_path())
        );
        let list = rect_of(&tree, super::list_key());
        assert_eq!(list.h, 8.0 * spacing::ROW_HEIGHT);
        let (_, tree) = card_of(&many[..3], window_tests::WIDE);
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
