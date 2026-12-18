//! The page of a tab with no document: the lead, the two verbs, a refusal
//! when a file was not opened, and the recent documents (spec "Pages and
//! states").

use std::path::{Path, PathBuf};

use celestina_app::{
    controls::{button_with_icon, card, row, section_label, ButtonKind},
    ViewCx,
};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::{spacing, type_scale};
use celestina_ui::{fit_end, fit_middle, view, Key, View};
use taffy::{AlignItems, LengthPercentageAuto};

use crate::copy;

/// The recents card is at most this wide. Token candidate: the spec's 420.
const CARD_MAX: f32 = 420.0;
/// How many recent documents the card lists. Token candidate.
pub const MAX_RECENTS: usize = 8;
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

/// The recent document of the row keyed `key`, among `recents`.
pub fn recent_of(key: Key, recents: &[PathBuf]) -> Option<&Path> {
    recents
        .iter()
        .take(MAX_RECENTS)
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
/// core's words for the file that did not open.
pub fn view(cx: &ViewCx<'_>, recents: &[PathBuf], refusal: Option<&str>) -> View {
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
        page = page.child(recent_card(cx, recents));
    }
    page
}

/// The name and the folder of a recent row cut to fit `room`: the name
/// from its end, the folder from its middle, so its last folders stay.
fn fitted(name: &str, folder: &str, room: f32) -> (String, String) {
    let name_glyph = GLYPH_EM * type_scale::BODY;
    let folder_glyph = GLYPH_EM * type_scale::CAPTION;
    let width = |text: &str, glyph: f32| text.chars().count() as f32 * glyph;
    let name = fit_end(name, room * NAME_SHARE, |n| width(n, name_glyph));
    let left = (room - width(&name, name_glyph)).max(0.0);
    let folder = fit_middle(folder, left, |f| width(f, folder_glyph));
    (name, folder)
}

fn recent_card(cx: &ViewCx<'_>, recents: &[PathBuf]) -> View {
    let width = CARD_MAX.min((cx.size.0 - 2.0 * spacing::LG).max(0.0));
    // The card's inset, the row's padding, the icon and two gaps.
    let room = width - 2.0 * (spacing::CARD_INSET + spacing::SM + spacing::MD) - ROW_ICON;
    let rows = recents
        .iter()
        .take(MAX_RECENTS)
        .enumerate()
        .map(|(at, path)| {
            let name = path
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            let folder = path
                .parent()
                .map_or_else(String::new, |p| p.display().to_string());
            let (name, folder) = fitted(&name, &folder, room.max(0.0));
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
    let mut column = view::col(Key::named("grafita-start-recents"))
        .width(width)
        .gap(spacing::XS)
        .child(section_label(
            Key::named("grafita-start-recents-label"),
            copy::RECENTS,
            cx,
        ));
    column = column.child(card(Key::named("grafita-start-card"), rows, cx));
    column
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use celestina_app::controls::testing::{laid_out, rect_of};
    use celestina_paint::IconKey;
    use celestina_ui::{Key, View, ViewKind};

    use crate::{app::Grafita, window_tests};

    #[test]
    fn a_long_folder_is_cut_inside_the_card() {
        let deep = "/mnt/samsungT7/JUEGOS/Grand Theft Auto 6/larp/mods/scripts/ui";
        let recents = vec![PathBuf::from(format!("{deep}/options.ini"))];
        let view =
            window_tests::surface_view(window_tests::WIDE, |cx| super::view(cx, &recents, None));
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
