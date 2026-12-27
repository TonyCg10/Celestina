//! The page of a tab with no document: the suite's start screen with the two
//! verbs, a refusal when a file was not opened, and the recent documents.

use std::path::{Path, PathBuf};

use celestina_app::{
    controls::{button_with_icon, ButtonKind},
    ScrollState, ViewCx,
};
use celestina_app_pieces::{recent_row, start, Recents, Start};
use celestina_ui::{Key, View};

use crate::copy;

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

/// The page: the start screen with its two verbs, the recents under it.
/// `refusal` is the core's words for the file that did not open; `scroll` is
/// the list's.
pub fn view(
    cx: &ViewCx<'_>,
    recents: &[PathBuf],
    refusal: Option<&str>,
    scroll: &ScrollState,
) -> View {
    let verbs = vec![
        button_with_icon(
            open_key(),
            "folder-open",
            copy::OPEN_FILE,
            ButtonKind::Main,
            true,
            cx,
        ),
        button_with_icon(
            new_key(),
            "file-plus",
            copy::NEW_DOCUMENT,
            ButtonKind::Normal,
            true,
            cx,
        ),
    ];
    let rows = recents
        .iter()
        .enumerate()
        .map(|(at, path)| recent_row(recent_key(at), path, cx))
        .collect();
    let spec = Start {
        icon: "file-text",
        title: copy::NO_DOCUMENT,
        lead: Some(copy::LEAD),
        actions: verbs,
        refusal,
        recents: Some(Recents {
            label: copy::RECENTS,
            rows,
            list_key: list_key(),
            scroll,
        }),
    };
    start("grafita-start", spec, cx)
}

#[cfg(test)]
mod tests {
    use celestina_paint::IconKey;
    use celestina_ui::{View, ViewKind};

    use crate::{app::Grafita, window_tests};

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
