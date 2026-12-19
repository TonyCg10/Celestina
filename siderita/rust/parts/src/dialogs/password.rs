//! The password of an encrypted archive: asked while extracting, kept in a
//! secret field that is wiped on every close, and asked again when wrong.

use std::path::PathBuf;

use celestina_app::{
    controls::{secret_text_field, ButtonKind},
    Key, SecretInput, ViewCx,
};
use celestina_paint::Role;
use celestina_ui::{Secret, View};

use super::{
    buttons, cancel_button, cancel_key, column, confirm_button, confirm_key, heading, paragraph,
    Answer, Confirmed,
};
use crate::copy;

pub fn field_key() -> Key {
    Key::named("sid-password-field")
}

pub struct PasswordDialog {
    archive: PathBuf,
    wrong: bool,
    input: SecretInput,
}

impl std::fmt::Debug for PasswordDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PasswordDialog")
            .field("archive", &self.archive)
            .field("wrong", &self.wrong)
            .finish_non_exhaustive()
    }
}

impl PasswordDialog {
    pub fn new(archive: PathBuf) -> PasswordDialog {
        PasswordDialog {
            archive,
            wrong: false,
            input: SecretInput::new(field_key()),
        }
    }

    pub fn archive(&self) -> &PathBuf {
        &self.archive
    }

    pub fn field_key(&self) -> Key {
        self.input.key()
    }

    pub fn input_mut(&mut self) -> &mut SecretInput {
        &mut self.input
    }

    pub fn is_wrong(&self) -> bool {
        self.wrong
    }

    /// The archive did not open with that password: the dialog stays, says
    /// so and asks again with an empty field.
    pub fn wrong(&mut self) {
        self.wrong = true;
        self.input.clear();
    }

    /// The secret typed, moved out; the field is empty after.
    pub fn take(&mut self) -> Secret {
        self.input.take()
    }

    fn name(&self) -> String {
        self.archive
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    /// The extract button is on while something is typed.
    pub fn can_extract(&self) -> bool {
        !self.input.is_empty()
    }

    pub fn press(&mut self, key: Key) -> Answer {
        if key == cancel_key() {
            self.input.clear();
            return Answer::Confirm(Confirmed::PasswordSkipped {
                archive: self.archive.clone(),
            });
        }
        if key == confirm_key() && self.can_extract() {
            return Answer::Confirm(Confirmed::Password {
                archive: self.archive.clone(),
            });
        }
        Answer::Stay
    }

    pub fn view(&self, cx: &ViewCx<'_>) -> View {
        let name = self.name();
        let (title, body) = if self.wrong {
            (copy::PASSWORD_WRONG_TITLE, copy::password_retry(&name))
        } else {
            (copy::PASSWORD_TITLE, copy::password_needed(&name))
        };
        let error: Option<&str> = None;
        column(
            "sid-password",
            vec![
                heading(cx, "sid-password-title", title),
                paragraph(cx, "sid-password-body", &body, Role::TextLo),
                secret_text_field(&self.input, copy::PASSWORD_PLACEHOLDER, error, cx),
                buttons(
                    "sid-password-buttons",
                    vec![
                        cancel_button(cx, copy::DIALOG_SKIP),
                        confirm_button(
                            cx,
                            copy::PASSWORD_EXTRACT,
                            ButtonKind::Main,
                            self.can_extract(),
                        ),
                    ],
                ),
            ],
        )
    }
}
