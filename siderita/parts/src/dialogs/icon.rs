//! The icon picker: the grid of folder or file icons an entry may carry
//! instead of its own, its current choice marked, a reset to clear it.

use std::path::PathBuf;

use celestina_app::{controls::ButtonKind, Key, ViewCx};
use celestina_paint::Role;
use celestina_tokens::generated::spacing;
use celestina_ui::{view, View};

use super::{buttons, column, confirm_button, confirm_key, heading, second_key, Answer, Confirmed};
use crate::copy;
use celestina_app::controls::button;

/// A cell and its glyph, in px (the Qt dialog's 78 and 42).
const CELL: f32 = 78.0;
const GLYPH: f32 = 42.0;
const COLUMNS: usize = 5;

/// The icons a folder may take: the semantic name stored and its glyph.
pub const FOLDER_ICONS: &[(&str, &str)] = &[
    ("folder", "folder"),
    ("folder-documents", "files"),
    ("folder-download", "folder-down"),
    ("folder-music", "music"),
    ("folder-pictures", "image"),
    ("folder-videos", "film"),
    ("folder-desktop", "monitor"),
    ("folder-templates", "layout-template"),
    ("folder-publicshare", "share-2"),
    ("folder-development", "folder-code"),
    ("folder-games", "gamepad-2"),
    ("folder-git", "folder-git-2"),
    ("folder-important", "folder-heart"),
    ("folder-cloud", "cloud"),
    ("folder-mail", "mail"),
    ("folder-print", "printer"),
    ("folder-sync", "folder-sync"),
    ("folder-text", "file-text"),
    ("folder-video", "file-video-camera"),
];

/// The icons a file may take.
pub const FILE_ICONS: &[(&str, &str)] = &[
    ("text-x-generic", "file"),
    ("text-x-script", "file-code"),
    ("application-json", "file-braces"),
    ("image-x-generic", "file-image"),
    ("video-x-generic", "file-video-camera"),
    ("audio-x-generic", "file-music"),
    ("application-pdf", "file-text"),
    ("application-x-archive", "file-archive"),
    ("application-x-executable", "binary"),
    ("font-x-generic", "type"),
    ("application-x-desktop", "app-window"),
];

pub fn cell_key(index: usize) -> Key {
    Key::indexed("sid-icon-cell", index as u64)
}

#[derive(Debug)]
pub struct IconDialog {
    path: PathBuf,
    folder: bool,
    current: Option<String>,
}

impl IconDialog {
    /// `folder` picks the folder set; `current` is the stored semantic name.
    pub fn new(path: PathBuf, current: Option<String>) -> IconDialog {
        let folder = path.is_dir();
        IconDialog {
            path,
            folder,
            current,
        }
    }

    /// A dialog for a known kind of entry.
    pub fn for_kind(path: PathBuf, folder: bool, current: Option<String>) -> IconDialog {
        IconDialog {
            path,
            folder,
            current,
        }
    }

    pub fn path(&self) -> &PathBuf {
        &self.path
    }

    pub fn options(&self) -> &'static [(&'static str, &'static str)] {
        if self.folder {
            FOLDER_ICONS
        } else {
            FILE_ICONS
        }
    }

    pub fn current(&self) -> Option<&str> {
        self.current.as_deref()
    }

    pub fn press(&mut self, key: Key) -> Answer {
        if key == confirm_key() {
            return Answer::Close;
        }
        if key == second_key() {
            return Answer::Confirm(Confirmed::Icon {
                path: self.path.clone(),
                icon: None,
            });
        }
        match self
            .options()
            .iter()
            .enumerate()
            .find(|(i, _)| cell_key(*i) == key)
        {
            Some((_, (name, _))) => Answer::Confirm(Confirmed::Icon {
                path: self.path.clone(),
                icon: Some(name),
            }),
            None => Answer::Stay,
        }
    }

    pub fn set_current(&mut self, current: Option<String>) {
        self.current = current;
    }

    fn cell(&self, i: usize, cx: &ViewCx<'_>) -> View {
        let (name, glyph) = self.options()[i];
        let tone = if self.folder {
            Role::AccentLink
        } else {
            Role::TextLo
        };
        let mut cell = view::col(cell_key(i))
            .size(CELL, CELL)
            .radius(cx.theme.radius_md)
            .interactive()
            .focusable()
            .label(name)
            .child(view::icon(Key::indexed("sid-icon-glyph", i as u64), glyph, GLYPH).tint(tone));
        cell.style.align_items = taffy::AlignItems::CENTER;
        cell.style.justify_content = taffy::JustifyContent::CENTER;
        if self.current.as_deref() == Some(name) {
            cell = cell.stroke(Role::HairlineControlHover).stroke_width(1.0);
        }
        cell
    }

    pub fn view(&self, cx: &ViewCx<'_>) -> View {
        let lines = self.options().len().div_ceil(COLUMNS);
        let grid = view::col(Key::named("sid-icon-grid"))
            .gap(spacing::SM)
            .children((0..lines).map(|r| {
                let last = ((r + 1) * COLUMNS).min(self.options().len());
                view::row(Key::indexed("sid-icon-line", r as u64))
                    .gap(spacing::SM)
                    .children((r * COLUMNS..last).map(|i| self.cell(i, cx)))
            }));
        column(
            "sid-icon",
            vec![
                heading(cx, "sid-icon-title", copy::ICON_TITLE),
                grid,
                buttons(
                    "sid-icon-buttons",
                    vec![
                        button(second_key(), copy::ICON_RESET, ButtonKind::Cancel, true, cx),
                        confirm_button(cx, copy::DIALOG_CLOSE, ButtonKind::Main, true),
                    ],
                ),
            ],
        )
    }
}
