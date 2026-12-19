//! The password dialog of a protected document (`"Documento protegido"`): the
//! toolkit's secret field, `"Cancelar"` and `"Abrir"`, and the wrong-password line.

use celestina_app::{
    controls::{button, secret_text_field, ButtonKind},
    SecretInput, ViewCx, WindowId,
};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::spacing;
use celestina_ui::{view, Key, View, MAX_SECRET_BYTES};
use taffy::JustifyContent;

use crate::copy;

/// The field of the window `window`'s dialog: keys are unique per window,
/// since `App::secret` finds the field by its key alone.
pub fn field_key(window: WindowId) -> Key {
    Key::indexed("calcita-password", window.0)
}

pub fn cancel_key() -> Key {
    Key::named("calcita-password-cancel")
}

pub fn open_key() -> Key {
    Key::named("calcita-password-open")
}

/// The dialog of one window.
pub struct PasswordAsk {
    input: SecretInput,
    /// The last password tried did not open the document.
    pub wrong: bool,
}

impl std::fmt::Debug for PasswordAsk {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PasswordAsk")
            .field("wrong", &self.wrong)
            .finish_non_exhaustive()
    }
}

impl PasswordAsk {
    pub fn new(window: WindowId) -> PasswordAsk {
        PasswordAsk {
            input: SecretInput::new(field_key(window)),
            wrong: false,
        }
    }

    pub fn key(&self) -> Key {
        self.input.key()
    }

    pub fn input(&mut self) -> &mut SecretInput {
        &mut self.input
    }

    /// Moves what was typed out for the worker, leaving the field empty;
    /// `None` while nothing is typed.
    pub fn take(&mut self) -> Option<String> {
        if self.input.is_empty() {
            return None;
        }
        // The field's own bound, so the buffer never grows and leaves no
        // copy behind in a freed block.
        let mut bytes = Vec::with_capacity(MAX_SECRET_BYTES);
        let written = self.input.take().write_to(&mut bytes);
        if written.is_err() {
            bytes.iter_mut().for_each(|b| *b = 0);
            return None;
        }
        match String::from_utf8(bytes) {
            Ok(password) => Some(password),
            Err(error) => {
                let mut bytes = error.into_bytes();
                bytes.iter_mut().for_each(|b| *b = 0);
                None
            }
        }
    }

    /// The dialog's content for the document `name`.
    pub fn view(&self, name: &str, cx: &ViewCx<'_>) -> View {
        let style = |size, weight, role| TextStyle {
            size,
            weight,
            tabular: false,
            role,
        };
        let title = view::text(
            Key::named("calcita-password-title"),
            copy::PASSWORD_TITLE,
            style(cx.theme.type_scale.title, Weight::Semibold, Role::TextHi),
        );
        let lead = view::text(
            Key::named("calcita-password-lead"),
            &copy::password_lead(name),
            style(cx.theme.type_scale.body, Weight::Regular, Role::TextLo),
        );
        let error = self.wrong.then_some(copy::WRONG_PASSWORD);
        let field = secret_text_field(&self.input, copy::PASSWORD, error, cx);
        let mut buttons = view::row(Key::named("calcita-password-buttons"))
            .gap(spacing::SM)
            .child(unfocusable(button(
                cancel_key(),
                copy::CANCEL,
                ButtonKind::Cancel,
                true,
                cx,
            )))
            .child(unfocusable(button(
                open_key(),
                copy::PASSWORD_OPEN,
                ButtonKind::Main,
                !self.input.is_empty(),
                cx,
            )));
        buttons.style.justify_content = JustifyContent::FLEX_END;
        view::col(Key::named("calcita-password-dialog"))
            .gap(spacing::MD)
            .children(vec![title, lead, field, buttons])
    }
}

/// `node` answers the pointer but takes no focus: the field stays the
/// dialog's one focusable node, so the keyboard leaving finds it focused and
/// the toolkit wipes it.
fn unfocusable(mut node: View) -> View {
    node.focusable = false;
    node
}
