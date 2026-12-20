//! The folder being browsed, one level, folders first (the Qt build's
//! `FolderList.qml`), and the crumbs of the path above it (`PathCrumbs.qml`):
//! the location's root icon, then one crumb per folder down to the current
//! one; within an analysis, the crumbs go on down to the analysed folder.

use celestina_app::{
    controls::{button, icon_button, spinner, ButtonKind, Label},
    list::{list, Rows},
    Key, View, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{icon, spacing};
use celestina_ui::{view, Plate};
use hematita_core::usage::tree::NodeId;
use hematita_engine::{analysis_session::lossy, browse::EntryKind};
use taffy::{AlignItems, JustifyContent, LengthPercentageAuto};

use super::{crumb_key, crumb_root_key, folder_key, Mode, Storage};
use crate::{
    copy::{self, storage as words},
    processes::table::{cut_to_width, size_text, text_style},
};

/// The widest a crumb's name is drawn, px at text scale 1. Token candidate.
const CRUMB_WIDTH: f32 = 160.0;
/// The width of the size column. Token candidate.
const SIZE_WIDTH: f32 = 96.0;

pub fn row_key(at: usize) -> Key {
    Key::indexed("hematita-storage-entry", at as u64)
}

impl Storage {
    pub(super) fn folder_row_of(&self, key: Key) -> Option<usize> {
        (0..self.entries.len()).find(|&at| row_key(at) == key)
    }

    pub(super) fn crumb_index(&self, key: Key) -> Option<usize> {
        (0..self.crumbs().len()).find(|&index| crumb_key(index) == key)
    }

    /// The crumbs' names, root first: the browsed path down to the scanned
    /// root, then the analysed folder's ancestors below it.
    pub fn crumbs(&self) -> Vec<String> {
        let mut crumbs: Vec<String> = self
            .stack
            .iter()
            .enumerate()
            .map(|(depth, path)| {
                if depth == 0 {
                    path.to_string_lossy().into_owned()
                } else {
                    path.file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_default()
                }
            })
            .collect();
        if let (Mode::Analysed, Some(tree)) = (self.mode, self.session.tree.as_ref()) {
            let chain: Vec<NodeId> = self.session.chain();
            for id in chain {
                crumbs.push(
                    tree.node(id)
                        .map(|node| lossy(&node.name))
                        .unwrap_or_default(),
                );
            }
        }
        crumbs
    }

    /// The crumbs as buttons: the locations' icon, then each folder after a
    /// chevron, the last one in bold, cut to `room` px.
    pub(super) fn crumbs_view(&self, room: f32, cx: &ViewCx<'_>) -> View {
        let part = |n: u64| Key::indexed("hematita-storage-crumb-part", n);
        let mut row = view::row(Key::named("hematita-storage-crumbs"))
            .width(room)
            .gap(spacing::XS)
            .clip()
            .child(icon_button(
                crumb_root_key(),
                "hard-drive",
                Label::new(copy::labels::ROOT),
                true,
                cx,
            ));
        row.style.align_items = AlignItems::CENTER;
        row.style.min_size.width = LengthPercentageAuto::length(0.0);
        if self.mode == Mode::Locations {
            return row;
        }
        let crumbs = self.crumbs();
        let widest = CRUMB_WIDTH * cx.text_scale;
        for (index, name) in crumbs.iter().enumerate() {
            row = row.child(
                view::icon(part(index as u64), "chevron-right", icon::SM).tint(Role::TextFaint),
            );
            let shown = cut_to_width(name, cx.theme.type_scale.body, widest);
            row = row.child(button(
                crumb_key(index),
                &shown,
                ButtonKind::Cancel,
                true,
                cx,
            ));
        }
        row
    }

    /// The browsed folder's entries in one card, `size` (width, height).
    pub(super) fn folder_view(&self, size: (f32, f32), cx: &ViewCx<'_>) -> View {
        let theme = cx.theme;
        let card = view::col(Key::named("hematita-storage-folder-card"))
            .size(size.0, size.1)
            .fill(Role::Card)
            .glass_plate()
            .radius(cx.theme.radius_lg)
            .padding(spacing::CARD_INSET);
        if self.entries.is_empty() {
            let content = if self.reading {
                spinner(Key::named("hematita-storage-folder-busy"), cx)
            } else {
                let (text, role) = if self.browse_failed {
                    (words::FOLDER_UNREADABLE, Role::Danger)
                } else {
                    (words::FOLDER_EMPTY, Role::TextLo)
                };
                view::text(
                    Key::named("hematita-storage-folder-empty"),
                    text,
                    text_style(theme.type_scale.row_secondary, Weight::Regular, false, role),
                )
            };
            let mut card = card.child(content);
            card.style.align_items = AlignItems::CENTER;
            card.style.justify_content = JustifyContent::CENTER;
            return card;
        }
        let inner = (
            (size.0 - 2.0 * spacing::CARD_INSET).max(0.0),
            (size.1 - 2.0 * spacing::CARD_INSET).max(0.0),
        );
        self.viewport.set(inner.1);
        let focused = cx.lit(folder_key()).focused;
        let cursor = self.folder_list.cursor();
        let body = list(
            folder_key(),
            &self.folder_list,
            Rows::Uniform {
                count: self.entries.len(),
                height: spacing::ROW_HEIGHT,
            },
            inner.1,
            |at| self.folder_row(at, inner.0, focused && cursor == Some(at), cx),
        );
        card.child(body)
    }

    fn folder_row(&self, at: usize, width: f32, cursor: bool, cx: &ViewCx<'_>) -> View {
        let Some(entry) = self.entries.get(at) else {
            return view::row(row_key(at)).height(spacing::ROW_HEIGHT);
        };
        let theme = cx.theme;
        let part = |n: u64| Key::indexed("hematita-storage-entry-cell", (at as u64) * 4 + n);
        let size_width = SIZE_WIDTH * cx.text_scale;
        let room = (width - 2.0 * spacing::MD - icon::SM - size_width - 2.0 * spacing::MD).max(0.0);
        let title = text_style(
            theme.type_scale.row_title,
            Weight::Regular,
            false,
            Role::TextHi,
        );
        let glyph = if entry.kind == EntryKind::Dir {
            "folder"
        } else {
            "file"
        };
        let size = if entry.kind == EntryKind::File {
            size_text(entry.apparent as f64)
        } else {
            words::NO_SIZE.to_owned()
        };
        let mut spacer = view::row(part(0)).grow();
        spacer.style.min_size.width = LengthPercentageAuto::length(0.0);
        let mut node = view::row(row_key(at))
            .width(width)
            .height(spacing::ROW_HEIGHT)
            .radius(cx.theme.radius_md)
            .plate(Plate::Row)
            .gap(spacing::MD)
            .padding_xy(spacing::MD, 0.0)
            .interactive()
            .clip()
            .children([
                view::icon(part(1), glyph, icon::SM).tint(Role::TextLo),
                view::text(
                    part(2),
                    &cut_to_width(&entry.name.to_string_lossy(), title.size, room),
                    title,
                ),
                spacer,
                view::text(
                    part(3),
                    &size,
                    text_style(
                        theme.type_scale.caption,
                        Weight::Regular,
                        true,
                        Role::TextLo,
                    ),
                ),
            ]);
        node.style.align_items = AlignItems::CENTER;
        if cursor {
            node = node.fill(Role::SurfaceSelected);
        }
        node
    }
}
