//! The quick look (`Space`): a sheet over the window that previews the entry
//! the cursor is on and steps to its neighbours. The body depends on the kind:
//! text as a sample with a gutter and `Editar`, a folder as its usage, and
//! an image, a track or a film in the media stage, anything else as
//! `Sin vista previa`.

use std::path::{Path, PathBuf};

use celestina_app::{
    controls::{button, ButtonKind},
    modal::{self, DialogSize},
    Key, ViewCx,
};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::icon;
use celestina_ui::{view, View};
use taffy::{AlignItems, JustifyContent};

use crate::{copy, icon::file_icon_name};

pub mod media;
pub mod text;
pub mod usage;

use usage::Usage;

/// The sheet: `min(720, W − 64) × min(H − 80, 640)` (the Qt build's card).
pub const SHEET_MAX: (f32, f32) = (720.0, 640.0);
pub const SHEET_INSET: (f32, f32) = (64.0, 80.0);
/// Heights of the header and the hint line (token candidates).
const HEADER_HEIGHT: f32 = 32.0;
const HINT_HEIGHT: f32 = 16.0;
/// The glyph of a preview that has none (token candidate).
const NONE_ICON: f32 = 56.0;

/// What takes the arrows and `Esc` while the sheet is open.
pub fn body_key() -> Key {
    Key::named("sid-ql-body")
}

pub fn edit_key() -> Key {
    Key::named("sid-ql-edit")
}

/// What the keys of the sheet do; Enter and Space reach the toolkit as the
/// same `Activate`, so the three that differ are named here for the host
/// that can tell them apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuickKey {
    Space,
    Enter,
    /// Ctrl+Enter: go to the entry the usage is on.
    CtrlEnter,
    Previous,
    Next,
}

/// What a key asks of the window.
#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    None,
    /// The sheet shows another entry now.
    Moved,
    Close,
    /// Close, and open the entry in its application.
    Open(PathBuf),
    /// Close, and go to the entry in the window.
    Go(PathBuf),
}

/// What the sheet shows of the current entry.
#[derive(Debug)]
pub enum Preview {
    /// The sample is being read.
    Loading,
    Text(text::Sample),
    /// The usage of the folder (the app's [`Usage`]).
    Folder,
    /// An image, a track or a film.
    Media(media::Media),
    /// A binary file.
    None,
}

/// The entries the sheet steps through and the one it shows.
#[derive(Debug)]
pub struct QuickLook {
    paths: Vec<PathBuf>,
    folders: Vec<bool>,
    at: usize,
    pub preview: Preview,
    /// Moves with every entry shown, so a sample read for another is dropped.
    generation: u64,
    body: std::cell::Cell<(f32, f32)>,
    window: std::cell::Cell<(f32, f32)>,
}

impl QuickLook {
    /// The sheet on entry `at` of `paths` (`folders` parallel to them);
    /// `None` when there is nothing to show.
    pub fn new(paths: Vec<PathBuf>, folders: Vec<bool>, at: usize) -> Option<QuickLook> {
        if paths.is_empty() || folders.len() != paths.len() {
            return None;
        }
        let at = at.min(paths.len() - 1);
        let mut quick = QuickLook {
            paths,
            folders,
            at,
            preview: Preview::None,
            generation: 0,
            body: std::cell::Cell::new((0.0, 0.0)),
            window: std::cell::Cell::new((0.0, 0.0)),
        };
        quick.show();
        Some(quick)
    }

    pub fn current(&self) -> &Path {
        &self.paths[self.at]
    }

    pub fn is_folder(&self) -> bool {
        self.folders[self.at]
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Whether the current entry is one the sheet reads a sample of.
    pub fn wants_sample(&self) -> bool {
        matches!(self.preview, Preview::Loading)
    }

    /// The picture the sheet asks the app to decode for this entry: the
    /// still itself, or a track's or film's cover.
    pub fn want(&self) -> Option<crate::thumbnails::Want> {
        let Preview::Media(media) = &self.preview else {
            return None;
        };
        let target = if media.timed() {
            media::COVER_PX
        } else {
            media::DECODE_PX
        };
        Some(crate::thumbnails::Want {
            key: self.generation,
            path: self.current().to_path_buf(),
            target,
        })
    }

    pub fn media(&self) -> Option<&media::Media> {
        match &self.preview {
            Preview::Media(media) => Some(media),
            _ => None,
        }
    }

    pub fn media_mut(&mut self) -> Option<&mut media::Media> {
        match &mut self.preview {
            Preview::Media(media) => Some(media),
            _ => None,
        }
    }

    /// The window's size the last view was built for.
    pub fn window(&self) -> (f32, f32) {
        self.window.get()
    }

    /// The body's size the last view laid out, in logical px: what a film's
    /// picture and the transport are sized to.
    pub fn body(&self) -> (f32, f32) {
        self.body.get()
    }

    /// Moves to the neighbour `by` entries away, if there is one.
    pub fn step(&mut self, by: isize) -> bool {
        let last = self.paths.len() as isize - 1;
        let next = (self.at as isize + by).clamp(0, last) as usize;
        if next == self.at {
            return false;
        }
        self.at = next;
        self.show();
        true
    }

    fn show(&mut self) {
        self.generation += 1;
        self.preview = if self.is_folder() {
            Preview::Folder
        } else if let Some(kind) = fluorita_core::MediaKind::classify_path(self.current()) {
            Preview::Media(media::Media::new(kind))
        } else {
            Preview::Loading
        };
    }

    /// The sample read for `generation` arrived; a binary file has none.
    pub fn sampled(&mut self, generation: u64, sample: Option<&str>) -> bool {
        if generation != self.generation || !self.wants_sample() {
            return false;
        }
        self.preview = match sample {
            Some(text) => Preview::Text(text::Sample::new(text)),
            None => Preview::None,
        };
        true
    }

    /// A key of the sheet that is not the usage's.
    pub fn key(&mut self, key: QuickKey) -> Step {
        match key {
            QuickKey::Space => Step::Close,
            QuickKey::Enter => Step::Open(self.current().to_path_buf()),
            QuickKey::CtrlEnter => Step::Go(self.current().to_path_buf()),
            QuickKey::Previous => redraw(self.step(-1)),
            QuickKey::Next => redraw(self.step(1)),
        }
    }

    /// The sheet's inner size (width, height) in a window of `cx.size`.
    pub fn room(cx: &ViewCx<'_>) -> (f32, f32) {
        let size = DialogSize::Sheet {
            max: SHEET_MAX,
            inset: SHEET_INSET,
        };
        let pad = 2.0 * cx.theme.spacing.lg;
        (
            (size.width(cx.size.0, cx.theme) - pad).max(0.0),
            (size.height(cx.size.1).unwrap_or(cx.size.1) - pad).max(0.0),
        )
    }

    pub fn view(&self, usage: &Usage, shown: &media::Shown, cx: &ViewCx<'_>) -> View {
        let room = QuickLook::room(cx);
        let scale = &cx.theme.type_scale;
        let name = self
            .current()
            .file_name()
            .unwrap_or(self.current().as_os_str())
            .to_string_lossy()
            .into_owned();
        let glyph = if self.is_folder() {
            "folder"
        } else {
            file_icon_name_of(self.current())
        };
        // The file is part of the keys of what shows it: next and previous
        // swap the name and the content by fading.
        let file = {
            use std::hash::{Hash, Hasher};
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            self.current().hash(&mut hasher);
            hasher.finish()
        };
        let mut header = view::row(Key::named("sid-ql-header"))
            .height(HEADER_HEIGHT)
            .gap(cx.theme.spacing.md);
        header.style.align_items = AlignItems::CENTER;
        header = header.children([
            view::icon(Key::indexed("sid-ql-icon", file), glyph, icon::SM).tint(Role::TextLo),
            view::text(
                Key::indexed("sid-ql-name", file),
                &name,
                TextStyle {
                    size: scale.row_title,
                    weight: Weight::Semibold,
                    tabular: false,
                    role: Role::TextHi,
                },
            )
            .grow(),
        ]);
        if matches!(self.preview, Preview::Text(_)) {
            header = header.child(button(
                edit_key(),
                copy::QL_EDIT,
                ButtonKind::Normal,
                true,
                cx,
            ));
        }
        let body_size = (
            room.0,
            (room.1 - HEADER_HEIGHT - HINT_HEIGHT - 2.0 * cx.theme.spacing.sm).max(0.0),
        );
        self.body.set(body_size);
        self.window.set(cx.size);
        let content = match &self.preview {
            Preview::Text(sample) => sample.view(body_size, cx),
            Preview::Folder => usage.view(body_size, cx),
            Preview::Media(media) => media.view(body_size, shown, cx),
            Preview::Loading => {
                view::col(Key::named("sid-ql-loading")).size(body_size.0, body_size.1)
            }
            Preview::None => nothing(body_size, cx),
        };
        let body = view::col(body_key())
            .size(body_size.0, body_size.1)
            .focusable()
            .child(
                view::col(Key::indexed("sid-ql-content", file))
                    .size(body_size.0, body_size.1)
                    .child(content),
            );
        let hint = if self.is_folder() {
            copy::QL_HINT_FOLDER
        } else {
            copy::QL_HINT_FILE
        };
        let mut hint = view::text(
            Key::named("sid-ql-hint"),
            hint,
            TextStyle {
                size: scale.caption,
                weight: Weight::Regular,
                tabular: false,
                role: Role::TextLo,
            },
        )
        .opacity(0.8);
        hint.style.align_self = Some(AlignItems::CENTER);
        let sheet = view::col(Key::named("sid-ql"))
            .size(room.0, room.1)
            .gap(cx.theme.spacing.sm)
            .children([header, body, hint]);
        modal::sized(
            DialogSize::Sheet {
                max: SHEET_MAX,
                inset: SHEET_INSET,
            },
            sheet,
        )
    }
}

fn redraw(moved: bool) -> Step {
    if moved {
        Step::Moved
    } else {
        Step::None
    }
}

fn file_icon_name_of(path: &Path) -> &'static str {
    file_icon_name(&siderita_model::entry::Entry::new(
        path,
        siderita_model::entry::EntryKind::File,
    ))
}

/// `Sin vista previa`: a glyph over a muted line, centred.
fn nothing(size: (f32, f32), cx: &ViewCx<'_>) -> View {
    let mut column = view::col(Key::named("sid-ql-none"))
        .size(size.0, size.1)
        .gap(cx.theme.spacing.md)
        .children([
            view::icon(Key::named("sid-ql-none-icon"), "file", NONE_ICON).tint(Role::TextLo),
            view::text(
                Key::named("sid-ql-none-text"),
                copy::QL_NONE,
                TextStyle {
                    size: cx.theme.type_scale.body,
                    weight: Weight::Regular,
                    tabular: false,
                    role: Role::TextLo,
                },
            ),
        ]);
    column.style.align_items = AlignItems::CENTER;
    column.style.justify_content = JustifyContent::CENTER;
    column
}
