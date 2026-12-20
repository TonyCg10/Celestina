//! The side list: every folder at once, one row per configured folder with
//! its item count, and the add verb pinned at the bottom; the 56 px rail
//! under 720 px.

use celestina_app::{
    controls::{button_with_icon, icon_button, ButtonKind, Label},
    nav::{self, NavMode},
    ViewCx,
};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::{border, icon, size, spacing};
use celestina_ui::{view, Key, Plate, View};
use fluorita_core::SourceId;
use taffy::{AlignItems, JustifyContent, LengthPercentageAuto};

use crate::{copy, library::Library};

/// The key prefix of the side list and the top bar.
pub const PREFIX: &str = "fluorita";

/// The gap between two rows: the base list's.
const ROW_GAP: f32 = 2.0;
/// The folder notices' type size. Token candidate.
const NOTICE_SIZE: f32 = 12.0;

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

/// What one row shows.
struct Row<'a> {
    key: Key,
    glyph: &'static str,
    name: &'a str,
    count: Option<usize>,
    /// What the pointer's popup says: the full path of a folder.
    tip: &'a str,
    current: bool,
}

/// One row: the glyph, then (in the list) the name and the count.
fn row(cx: &ViewCx<'_>, mode: NavMode, spec: Row<'_>) -> View {
    let Row {
        key,
        glyph,
        name,
        count,
        tip,
        current,
    } = spec;
    let ink = if current { Role::TextHi } else { Role::TextLo };
    let mut row = view::row(key)
        .height(spacing::ROW_HEIGHT)
        .radius(cx.theme.radius_md)
        .plate(Plate::Piece)
        .ring_outside(border::FOCUS)
        .interactive()
        .focusable()
        .child(
            view::icon(
                Key::indexed("fluorita-nav-glyph", key_hash(key)),
                glyph,
                icon::MD,
            )
            .tint(if current { Role::AccentLink } else { ink }),
        );
    if current {
        row = row.fill(Role::SurfaceSelected);
    }
    row.style.align_items = AlignItems::CENTER;
    match mode {
        NavMode::List => {
            let title = TextStyle {
                size: cx.theme.type_scale.body,
                weight: if current {
                    Weight::Semibold
                } else {
                    Weight::Regular
                },
                tabular: false,
                role: ink,
            };
            row = row
                .padding_xy(spacing::MD, 0.0)
                .gap(spacing::MD)
                .child(view::text(
                    Key::indexed("fluorita-nav-name", key_hash(key)),
                    name,
                    title,
                ));
            if let Some(count) = count {
                let caption = TextStyle {
                    size: cx.theme.type_scale.mini,
                    weight: Weight::Regular,
                    tabular: true,
                    role: Role::TextLo,
                };
                let mut shown = view::text(
                    Key::indexed("fluorita-nav-count", key_hash(key)),
                    &count.to_string(),
                    caption,
                );
                shown.style.margin.left = LengthPercentageAuto::auto();
                row = row.child(shown);
            }
            row.label(tip.to_owned())
        }
        NavMode::Rail => {
            row.style.justify_content = JustifyContent::CENTER;
            row.label(tip.to_owned())
        }
    }
}

fn key_hash(key: Key) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    key.hash(&mut hasher);
    hasher.finish()
}

/// The side list of a window `cx.size` wide and `height` tall.
pub fn view(library: &Library, cx: &ViewCx<'_>, height: f32) -> View {
    let mode = nav::mode(cx.size.0);
    let mut list = view::col(nav::root_key(PREFIX)).gap(ROW_GAP).child(row(
        cx,
        mode,
        Row {
            key: all_key(),
            glyph: "files",
            name: copy::ALL,
            count: None,
            tip: copy::ALL,
            current: library.selected().is_none(),
        },
    ));
    for (index, source) in library.sources().iter().enumerate() {
        list = list.child(row(
            cx,
            mode,
            Row {
                key: folder_key(index),
                glyph: "folder",
                name: &source.name,
                count: Some(source.items),
                tip: &source.location,
                current: library.selected() == Some(source.id),
            },
        ));
    }
    let mut side = view::col(Key::named("fluorita-side"))
        .size(nav::width(mode), height)
        .padding_sides(spacing::XS, spacing::SM, size::WINDOW_MARGIN)
        .child(list)
        .child(view::col(Key::named("fluorita-side-space")).grow());
    if let (Some(notice), NavMode::List) = (library.folder_notice(), mode) {
        let style = TextStyle {
            size: NOTICE_SIZE,
            weight: Weight::Regular,
            tabular: false,
            role: Role::Danger,
        };
        side = side.child(view::text(
            Key::named("fluorita-folder-notice"),
            notice,
            style,
        ));
    }
    let choosing = library.choosing_folder();
    let add = match mode {
        NavMode::List => button_with_icon(
            add_key(),
            "folder-plus",
            if choosing {
                copy::CHOOSING_FOLDER
            } else {
                copy::ADD_FOLDER
            },
            ButtonKind::Normal,
            !choosing,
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
    side.child(add)
}
