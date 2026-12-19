//! The dialog that names a new folder or a new file: the name is judged under the field
//! before anything is created (`siderita-ops` refuses the same names later).

use std::ffi::OsString;
use std::path::PathBuf;

use celestina_app::{
    controls::{text_field, ButtonKind},
    FieldId, Key, ViewCx,
};
use celestina_ui::View;

use super::{
    buttons, cancel_button, cancel_key, column, confirm_button, confirm_key, heading, Answer,
    Confirmed, FIELD_NAME,
};
use crate::copy;

/// The longest name a file system takes, in bytes.
const NAME_MAX: usize = 255;

pub fn field_key() -> Key {
    Key::named("sid-name-field")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameKind {
    Folder,
    File,
}

#[derive(Debug)]
pub struct NameDialog {
    kind: NameKind,
    dir: PathBuf,
    text: String,
    existing: Vec<OsString>,
}

impl NameDialog {
    pub fn new(kind: NameKind, dir: PathBuf, existing: Vec<OsString>) -> NameDialog {
        NameDialog {
            kind,
            dir,
            text: String::new(),
            existing,
        }
    }

    pub fn kind(&self) -> NameKind {
        self.kind
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn set_text(&mut self, text: &str) {
        self.text = text.to_owned();
    }

    /// Why the typed name cannot be created, worded for the person; nothing
    /// is said while the field is empty (the button is off).
    pub fn error(&self) -> Option<String> {
        let name = self.text.as_str();
        if name.is_empty() {
            return None;
        }
        if name.contains('/') {
            return Some(copy::NAME_SLASH.to_owned());
        }
        if name == "." || name == ".." {
            return Some(copy::NAME_RESERVED.to_owned());
        }
        if name.contains('\0') {
            return Some(copy::NAME_NUL.to_owned());
        }
        if name.len() > NAME_MAX {
            return Some(copy::NAME_TOO_LONG.to_owned());
        }
        if self
            .existing
            .iter()
            .any(|e| e.as_encoded_bytes() == name.as_bytes())
        {
            return Some(copy::name_exists(name));
        }
        None
    }

    /// Whether the create button is on.
    pub fn can_create(&self) -> bool {
        !self.text.is_empty() && self.error().is_none()
    }

    pub fn press(&mut self, key: Key) -> Answer {
        if key == cancel_key() {
            return Answer::Close;
        }
        if key != confirm_key() || !self.can_create() {
            return Answer::Stay;
        }
        let name = OsString::from(self.text.clone());
        let dir = self.dir.clone();
        Answer::Confirm(match self.kind {
            NameKind::Folder => Confirmed::NewFolder { dir, name },
            NameKind::File => Confirmed::NewFile { dir, name },
        })
    }

    pub fn typed(&mut self, id: FieldId, text: &str) {
        if id == FIELD_NAME {
            self.set_text(text);
        }
    }

    /// The field starts empty.
    pub fn fill(&self) -> Vec<(FieldId, String)> {
        Vec::new()
    }

    pub fn title(&self) -> &'static str {
        match self.kind {
            NameKind::Folder => copy::NEW_FOLDER_TITLE,
            NameKind::File => copy::NEW_FILE_TITLE,
        }
    }

    pub fn view(&self, cx: &ViewCx<'_>) -> View {
        let error = self.error();
        column(
            "sid-name",
            vec![
                heading(cx, "sid-name-title", self.title()),
                text_field(
                    field_key(),
                    FIELD_NAME,
                    copy::NAME_LABEL,
                    error.as_deref(),
                    true,
                    cx,
                ),
                buttons(
                    "sid-name-buttons",
                    vec![
                        cancel_button(cx, copy::DIALOG_CANCEL),
                        confirm_button(cx, copy::NEW_CREATE, ButtonKind::Main, self.can_create()),
                    ],
                ),
            ],
        )
    }
}
