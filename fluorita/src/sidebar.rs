//! The side list: every folder at once, one row per configured folder with
//! its item count, on the suite's shared list, and the add verb in its
//! footer; the 56 px rail under 720 px.

use celestina_app::{
    controls::{button_within, icon_button, ButtonKind, Label},
    nav::{self, side_list_entries, NavEntry, NavMode},
    ViewCx,
};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::spacing;
use celestina_ui::{view, Key, View};
use fluorita_core::SourceId;

use crate::{copy, library::Library};

/// The key prefix of the side list and the top bar.
pub const PREFIX: &str = "fluorita";

/// How wide the side list is in a window `window_width` wide.
pub fn width_of(window_width: f32) -> f32 {
    nav::width(nav::mode(window_width))
}

/// What a row of the side list stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    All,
    Folder(SourceId),
    Add,
}

pub fn all_key() -> Key {
    nav::item_key_at(PREFIX, 0)
}

/// The row of the folder at `index` of the configuration.
pub fn folder_key(index: usize) -> Key {
    nav::item_key_at(PREFIX, index + 1)
}

pub fn add_key() -> Key {
    Key::named("fluorita-add-folder")
}

/// What the node keyed `key` is, if it is a row of the list.
pub fn hit(library: &Library, key: Key) -> Option<Hit> {
    if key == all_key() {
        return Some(Hit::All);
    }
    if key == add_key() {
        return Some(Hit::Add);
    }
    library
        .sources()
        .iter()
        .enumerate()
        .find(|(index, _)| folder_key(*index) == key)
        .map(|(_, source)| Hit::Folder(source.id))
}

/// The list's entries: "Todo", then one item per folder with its count as the badge.
fn entries(library: &Library) -> Vec<NavEntry<'_>> {
    let mut out = vec![NavEntry::Item {
        icon: "files",
        title: copy::ALL,
        badge: 0,
    }];
    out.extend(library.sources().iter().map(|source| NavEntry::Item {
        icon: "folder",
        title: &source.name,
        badge: u32::try_from(source.items).unwrap_or(u32::MAX),
    }));
    out
}

/// The place among the items of the lit one: "Todo" or the selected folder.
fn current(library: &Library) -> usize {
    match library.selected() {
        None => 0,
        Some(id) => library
            .sources()
            .iter()
            .position(|source| source.id == id)
            .map_or(usize::MAX, |index| index + 1),
    }
}

/// The side list of a window `cx.size` wide.
pub fn view(library: &Library, cx: &ViewCx<'_>) -> View {
    let mode = nav::mode(cx.size.0);
    let choosing = library.choosing_folder();
    let add = match mode {
        NavMode::List => button_within(
            add_key(),
            Some("folder-plus"),
            if choosing {
                copy::CHOOSING_FOLDER
            } else {
                copy::ADD_FOLDER
            },
            ButtonKind::Normal,
            !choosing,
            nav::footer_room(),
            cx,
        )
        .label(copy::ADD_FOLDER_TIP.to_owned()),
        NavMode::Rail => icon_button(
            add_key(),
            "folder-plus",
            Label::new(copy::ADD_FOLDER_TIP),
            !choosing,
            cx,
        ),
    };
    let mut footer = view::col(Key::named("fluorita-side-footer")).gap(spacing::SM);
    if let (Some(notice), NavMode::List) = (library.folder_notice(), mode) {
        let style = TextStyle {
            size: cx.theme.type_scale.caption,
            weight: Weight::Regular,
            tabular: false,
            role: Role::Danger,
        };
        footer = footer.child(view::text(
            Key::named("fluorita-folder-notice"),
            notice,
            style,
        ));
    }
    footer = footer.child(add);
    side_list_entries(
        cx.theme,
        PREFIX,
        &entries(library),
        current(library),
        cx.size.0,
        Some(footer),
    )
}
