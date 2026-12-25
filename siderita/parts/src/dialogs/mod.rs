//! Siderita's dialogs (spec "Dialogs"): pure state per dialog, the view each
//! draws over the modal base, and the [`Confirmed`] request a confirmed one
//! hands back to the app. Writing files is `ops` (chunk 12); nothing here does.

use std::ffi::OsString;
use std::path::PathBuf;

use celestina_app::{
    controls::{button, ButtonKind},
    modal::{self, DialogSize},
    FieldId, Key, SecretInput, ViewCx,
};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::spacing;
use celestina_ui::{view, View};
use taffy::JustifyContent;

use crate::actions::{DialogOp, Request, WriteOp};

pub mod batch;
pub mod compress;
pub mod conflict;
pub mod format;
pub mod icon;
pub mod name;
pub mod open_with;
pub mod password;
pub mod properties;
pub mod purge;

pub use batch::BatchDialog;
pub use compress::{ArchiveFormat, CompressDialog};
pub use conflict::{ConflictDialog, Resolution};
pub use format::{FormatDialog, FormatTarget, FsKind};
pub use icon::IconDialog;
pub use name::{NameDialog, NameKind};
pub use open_with::OpenWithDialog;
pub use password::PasswordDialog;
pub use properties::PropertiesDialog;
pub use purge::PurgeDialog;

#[cfg(test)]
mod tests;

/// The primary button of every dialog (one dialog is open at a time).
pub fn confirm_key() -> Key {
    Key::named("sid-dialog-confirm")
}

pub fn cancel_key() -> Key {
    Key::named("sid-dialog-cancel")
}

/// A second button beside the primary: keep both, reset, make default.
pub fn second_key() -> Key {
    Key::named("sid-dialog-second")
}

/// A third button: skip, of the conflict.
pub fn third_key() -> Key {
    Key::named("sid-dialog-third")
}

/// The field ids of the dialogs, unique in the window.
pub const FIELD_NAME: FieldId = FieldId(0x5344_0101);
pub const FIELD_FIND: FieldId = FieldId(0x5344_0102);
pub const FIELD_REPLACE: FieldId = FieldId(0x5344_0103);
pub const FIELD_PATTERN: FieldId = FieldId(0x5344_0104);
pub const FIELD_START: FieldId = FieldId(0x5344_0105);
pub const FIELD_LABEL: FieldId = FieldId(0x5344_0106);

/// What the app tells a dialog it opens: the names in the folder on screen
/// and the facts of the volume a format would erase, when it has them.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    /// File names of the folder on screen.
    pub existing: Vec<OsString>,
    pub volume: Option<FormatTarget>,
    /// Seconds east of UTC, for the dates a dialog shows.
    pub utc_offset: i64,
}

/// What a dialog did with a press, a key or a field's change.
#[derive(Debug, PartialEq, Eq)]
pub enum Answer {
    /// Nothing the app needs to know.
    Stay,
    Close,
    /// A confirmed dialog; the app writes it (chunk 12) and closes the
    /// dialog except for a password, which closes when the archive opens.
    Confirm(Confirmed),
}

/// What a confirmed dialog asks for.
#[derive(Debug, PartialEq, Eq)]
pub enum Confirmed {
    NewFolder {
        dir: PathBuf,
        name: OsString,
    },
    NewFile {
        dir: PathBuf,
        name: OsString,
    },
    /// Only the entries whose name changes.
    BatchRename(Vec<(PathBuf, OsString)>),
    Compress {
        sources: Vec<PathBuf>,
        into: PathBuf,
        name: String,
        format: ArchiveFormat,
    },
    /// Try the password the dialog holds ([`PasswordDialog::take`]).
    Password {
        archive: PathBuf,
    },
    /// The batch goes on without this archive.
    PasswordSkipped {
        archive: PathBuf,
    },
    Conflict {
        resolution: Resolution,
        /// The choice applies to every conflict left.
        all: bool,
    },
    Purge(Vec<PathBuf>),
    Format {
        device: String,
        fs: FsKind,
        label: String,
        quick: bool,
        whole_disk: bool,
    },
    OpenWith {
        path: PathBuf,
        app_id: String,
        make_default: bool,
    },
    /// The folder of the properties goes to Hematita's storage section.
    Hematita(PathBuf),
    /// `None` clears the custom icon.
    Icon {
        path: PathBuf,
        icon: Option<&'static str>,
    },
}

/// The dialog on screen.
#[derive(Debug)]
pub enum Dialog {
    Name(NameDialog),
    Batch(BatchDialog),
    Compress(CompressDialog),
    Password(PasswordDialog),
    Conflict(ConflictDialog),
    Purge(PurgeDialog),
    Format(FormatDialog),
    Properties(Box<PropertiesDialog>),
    OpenWith(OpenWithDialog),
    Icon(IconDialog),
}

impl Dialog {
    /// The dialog a request asks for, or the request back when it is not a
    /// question (a file write, or an in-place rename).
    pub fn from_request(request: Request, facts: &Facts) -> Result<Dialog, Request> {
        match request {
            Request::Write(WriteOp::NewFolder(dir)) => Ok(Dialog::Name(NameDialog::new(
                NameKind::Folder,
                dir,
                facts.existing.clone(),
            ))),
            Request::Write(WriteOp::NewFile(dir)) => Ok(Dialog::Name(NameDialog::new(
                NameKind::File,
                dir,
                facts.existing.clone(),
            ))),
            Request::Write(WriteOp::Purge(paths)) if !paths.is_empty() => {
                Ok(Dialog::Purge(PurgeDialog::new(paths)))
            }
            Request::Dialog(DialogOp::BatchRename(paths)) if paths.len() > 1 => Ok(Dialog::Batch(
                BatchDialog::new(paths, facts.existing.clone()),
            )),
            Request::Dialog(DialogOp::Compress(paths)) if !paths.is_empty() => Ok(
                Dialog::Compress(CompressDialog::new(paths, facts.existing.clone())),
            ),
            Request::Dialog(DialogOp::OpenWith(path)) => {
                Ok(Dialog::OpenWith(OpenWithDialog::new(path)))
            }
            Request::Dialog(DialogOp::ChangeIcon(path)) => {
                Ok(Dialog::Icon(IconDialog::new(path, None)))
            }
            Request::Dialog(DialogOp::Properties(paths)) => match paths.into_iter().next() {
                Some(path) => Ok(Dialog::Properties(Box::new(PropertiesDialog::new(
                    path,
                    facts.utc_offset,
                )))),
                None => Err(Request::None),
            },
            Request::Dialog(DialogOp::Format(device)) => match &facts.volume {
                Some(target) if target.device == device => {
                    Ok(Dialog::Format(FormatDialog::new(target.clone())))
                }
                _ => Err(Request::Dialog(DialogOp::Format(device))),
            },
            other => Err(other),
        }
    }

    /// The card's body, sized for the modal layer.
    pub fn view(&self, cx: &ViewCx<'_>) -> View {
        let (size, body) = match self {
            Dialog::Name(d) => (DialogSize::Base, d.view(cx)),
            Dialog::Batch(d) => (DialogSize::XWide, d.view(cx)),
            Dialog::Compress(d) => (DialogSize::Base, d.view(cx)),
            Dialog::Password(d) => (DialogSize::Base, d.view(cx)),
            Dialog::Conflict(d) => (DialogSize::XWide, d.view(cx)),
            Dialog::Purge(d) => (DialogSize::Base, d.view(cx)),
            Dialog::Format(d) => (DialogSize::Wide, d.view(cx)),
            Dialog::Properties(d) => (d.size(), d.view(cx)),
            Dialog::OpenWith(d) => (DialogSize::Wide, d.view(cx)),
            Dialog::Icon(d) => (DialogSize::XWide, d.view(cx)),
        };
        modal::sized(size, body)
    }

    /// A click or an activation of the node keyed `key`.
    pub fn press(&mut self, key: Key) -> Answer {
        match self {
            Dialog::Name(d) => d.press(key),
            Dialog::Batch(d) => d.press(key),
            Dialog::Compress(d) => d.press(key),
            Dialog::Password(d) => d.press(key),
            Dialog::Conflict(d) => d.press(key),
            Dialog::Purge(d) => d.press(key),
            Dialog::Format(d) => d.press(key),
            Dialog::Properties(d) => d.press(key),
            Dialog::OpenWith(d) => d.press(key),
            Dialog::Icon(d) => d.press(key),
        }
    }

    /// Enter in a field: the primary button, when it is on.
    pub fn enter(&mut self) -> Answer {
        self.press(confirm_key())
    }

    /// Escape, or a click on the scrim.
    pub fn dismiss(&mut self) -> Answer {
        match self {
            Dialog::Password(d) => d.press(cancel_key()),
            Dialog::Conflict(d) => d.press(cancel_key()),
            _ => Answer::Close,
        }
    }

    /// The field `id` now holds `text`.
    pub fn typed(&mut self, id: FieldId, text: &str) {
        match self {
            Dialog::Name(d) => d.typed(id, text),
            Dialog::Batch(d) => d.typed(id, text),
            Dialog::Compress(d) => d.typed(id, text),
            Dialog::Format(d) => d.typed(id, text),
            _ => {}
        }
    }

    /// The text each field starts with, set once the first frame shows them.
    pub fn fill(&self) -> Vec<(FieldId, String)> {
        match self {
            Dialog::Name(d) => d.fill(),
            Dialog::Batch(d) => d.fill(),
            Dialog::Compress(d) => d.fill(),
            Dialog::Format(d) => d.fill(),
            _ => Vec::new(),
        }
    }

    /// The node that takes the focus as the dialog opens.
    pub fn focus(&self) -> Option<Key> {
        match self {
            Dialog::Name(_) => Some(name::field_key()),
            Dialog::Batch(_) => Some(batch::pattern_key()),
            Dialog::Compress(_) => Some(compress::field_key()),
            Dialog::Password(d) => Some(d.field_key()),
            Dialog::Format(_) => Some(format::field_key()),
            _ => None,
        }
    }

    /// A wheel notch over the dialog.
    pub fn wheel(&mut self, dy: f32) -> bool {
        match self {
            Dialog::Batch(d) => d.wheel(dy),
            _ => false,
        }
    }

    pub fn follow(&mut self, cx: &mut celestina_app::TickCx<'_>) {
        if let Dialog::Batch(d) = self {
            d.follow(cx);
        }
    }

    /// The password field the node keyed `key` shows.
    pub fn secret(&mut self, key: Key) -> Option<&mut SecretInput> {
        match self {
            Dialog::Password(d) if d.field_key() == key => Some(d.input_mut()),
            _ => None,
        }
    }
}

/// A line of text in the dialog's body.
pub(crate) fn text_style(cx: &ViewCx<'_>, size: f32, weight: Weight, role: Role) -> TextStyle {
    let _ = cx;
    TextStyle {
        size,
        weight,
        tabular: false,
        role,
    }
}

/// The heading of a dialog.
pub(crate) fn heading(cx: &ViewCx<'_>, name: &'static str, text: &str) -> View {
    view::text(
        Key::named(name),
        text,
        text_style(
            cx,
            cx.theme.type_scale.row_title,
            Weight::Semibold,
            Role::TextHi,
        ),
    )
}

/// A muted paragraph under a heading, wrapped to the card.
pub(crate) fn paragraph(cx: &ViewCx<'_>, name: &'static str, text: &str, role: Role) -> View {
    view::text(
        Key::named(name),
        text,
        text_style(cx, cx.theme.type_scale.row_secondary, Weight::Regular, role),
    )
}

/// The row of buttons, right aligned: cancel first, then the others.
pub(crate) fn buttons(name: &'static str, items: Vec<View>) -> View {
    let mut row = view::row(Key::named(name)).gap(spacing::SM).children(items);
    row.style.justify_content = JustifyContent::FLEX_END;
    row
}

pub(crate) fn cancel_button(cx: &ViewCx<'_>, label: &str) -> View {
    button(cancel_key(), label, ButtonKind::Cancel, true, cx)
}

pub(crate) fn confirm_button(cx: &ViewCx<'_>, label: &str, kind: ButtonKind, on: bool) -> View {
    button(confirm_key(), label, kind, on, cx)
}

/// The dialog's column: its parts, a medium gap apart.
pub(crate) fn column(name: &'static str, parts: Vec<View>) -> View {
    view::col(Key::named(name)).gap(spacing::MD).children(parts)
}

/// A size as the dialogs of today write it: one decimal with the Spanish
/// comma from KiB's neighbour up (`29,8 GiB`), KiB whole, bytes plain.
pub fn size_es(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    match unit {
        0 => format!("{bytes} B"),
        1 => format!("{value:.0} KiB"),
        _ => format!("{value:.1} {}", UNITS[unit]).replace('.', ","),
    }
}
