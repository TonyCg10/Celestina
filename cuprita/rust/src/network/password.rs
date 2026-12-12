//! The Wi-Fi password dialog and the one copy of the secret that leaves it.
//!
//! The person types into a [`SecretInput`], the toolkit's field: it holds the
//! secret, shows dots and prints, copies and compares nothing. Pressing
//! Connect (or Enter) moves the secret out of the field into a
//! [`JoinSecret`], which goes to the worker by value and is zeroed when the
//! join call returns. Cancel, Escape and the keyboard leaving the window wipe
//! the field. Nothing of the secret is ever in a message's `Debug`, a log or a
//! state.
//!
//! While the dialog is open the password field is its only focusable node, so
//! the keyboard leaving the window always finds it focused and the toolkit
//! wipes it (it wipes only a focused field). Enter submits and Escape cancels
//! from the field; Connect and Cancel answer the pointer.

use celestina_app::{
    controls::{button, secret_text_field, ButtonKind},
    Key, Secret, SecretInput, View, ViewCx,
};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::spacing;
use celestina_ui::{view, MAX_SECRET_BYTES};
use taffy::JustifyContent;
use zeroize::Zeroizing;

use crate::copy;

/// The fewest bytes a Wi-Fi passphrase has (WPA's own bound).
pub const MIN_BYTES: usize = 8;
/// The most bytes of a passphrase of any content; the domain counts bytes
/// too (`cuprita-core` `check_psk`), so a letter with an accent counts two.
pub const MAX_BYTES: usize = 63;
/// A raw key: exactly this many hexadecimal digits.
pub const RAW_KEY_BYTES: usize = 64;

/// The key of the password field.
pub fn field_key() -> Key {
    Key::named("cuprita-network-password")
}

/// The key of the Connect button.
pub fn connect_key() -> Key {
    Key::named("cuprita-network-password-connect")
}

/// The key of the Cancel button.
pub fn cancel_key() -> Key {
    Key::named("cuprita-network-password-cancel")
}

/// The secret on its way to the backend: a buffer that is zeroed when it
/// drops. It has no `Clone`, `PartialEq` or readable `Debug`.
pub struct JoinSecret(Zeroizing<Vec<u8>>);

impl JoinSecret {
    /// Moves `secret` into the buffer; `secret` drops, and so wipes, as it
    /// goes. `None` only if the field cannot be written out, which a memory
    /// buffer does not do.
    pub fn from_secret(secret: Secret) -> Option<JoinSecret> {
        // The field's own bound, so the buffer never grows and never leaves a
        // copy of the secret behind in a freed block.
        let mut buffer = Zeroizing::new(Vec::with_capacity(MAX_SECRET_BYTES));
        secret.write_to(&mut *buffer).ok()?;
        Some(JoinSecret(buffer))
    }

    /// The text the backend takes, if the bytes are text (a field only holds
    /// text).
    pub fn as_str(&self) -> Option<&str> {
        std::str::from_utf8(&self.0).ok()
    }
}

impl std::fmt::Debug for JoinSecret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("JoinSecret(<redacted>)")
    }
}

/// The dialog of one network.
pub struct Dialog {
    /// The row the password is for.
    pub id: String,
    pub name: String,
    /// The network is saved: enter the new secret into its profile
    /// (`Network::rejoin`) instead of joining it afresh.
    pub rejoin: bool,
    input: SecretInput,
}

/// What the dialog asks of the page after an event.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The event was not the dialog's.
    No,
    /// The dialog changed.
    Changed,
    /// The person gave up; the dialog is spent.
    Cancelled,
}

impl Dialog {
    pub fn new(id: &str, name: &str, rejoin: bool) -> Dialog {
        Dialog {
            id: id.to_owned(),
            name: name.to_owned(),
            rejoin,
            input: SecretInput::new(field_key()),
        }
    }

    /// The field the toolkit's key handler edits.
    pub fn input(&mut self) -> &mut SecretInput {
        &mut self.input
    }

    /// Whether the typed length is one the domain takes: 8 to 63 bytes of
    /// any content, or exactly 64 hexadecimal digits.
    fn acceptable(&self) -> bool {
        match self.input.len() {
            MIN_BYTES..=MAX_BYTES => true,
            RAW_KEY_BYTES => self.input.is_ascii_hex(),
            _ => false,
        }
    }

    /// Whether Connect is enabled: what the domain would accept.
    pub fn connectable(&self) -> bool {
        self.acceptable()
    }

    /// Whether the hint line shows: something is typed and Connect is off.
    pub fn hint_shown(&self) -> bool {
        !self.input.is_empty() && !self.acceptable()
    }

    /// Wipes what was typed.
    pub fn wipe(&mut self) {
        self.input.clear();
    }

    /// Whether nothing is typed (the field itself, not a copy).
    pub fn is_empty(&self) -> bool {
        self.input.is_empty()
    }

    /// Moves the secret out for the worker, leaving the field empty; `None`
    /// when Connect is not enabled.
    pub fn take(&mut self) -> Option<JoinSecret> {
        if !self.connectable() {
            return None;
        }
        JoinSecret::from_secret(self.input.take())
    }

    /// The dialog's content: the title, the field, the hint and the buttons
    /// (the preview's `.dlg`).
    pub fn view(&self, cx: &ViewCx<'_>) -> View {
        let title = view::text(
            Key::named("cuprita-network-password-title"),
            &copy::password_title(&self.name),
            TextStyle {
                size: cx.theme.type_scale.title,
                weight: Weight::Semibold,
                tabular: false,
                role: Role::TextHi,
            },
        );
        let field = secret_text_field(&self.input, copy::PASSWORD_PLACEHOLDER, None, cx);
        let mut hint = view::text(
            Key::named("cuprita-network-password-hint"),
            copy::PASSWORD_HINT,
            TextStyle {
                size: cx.theme.type_scale.row_secondary,
                weight: Weight::Regular,
                tabular: false,
                role: Role::TextLo,
            },
        );
        // The line keeps its room while it is silent, so the dialog does not
        // jump as the person types.
        if !self.hint_shown() {
            hint = hint.opacity(0.0);
        }
        let mut buttons = view::row(Key::named("cuprita-network-password-buttons"))
            .gap(spacing::SM)
            .children(vec![
                unfocusable(button(
                    cancel_key(),
                    copy::CANCEL,
                    ButtonKind::Cancel,
                    true,
                    cx,
                )),
                unfocusable(button(
                    connect_key(),
                    copy::CONNECT,
                    ButtonKind::Main,
                    self.connectable(),
                    cx,
                )),
            ]);
        buttons.style.justify_content = JustifyContent::FLEX_END;
        view::col(Key::named("cuprita-network-password-dialog"))
            .gap(spacing::MD)
            .children(vec![title, field, hint, buttons])
    }
}

/// `node` still answers the pointer but takes no focus: the password field
/// stays the dialog's one focusable node.
fn unfocusable(mut node: View) -> View {
    node.focusable = false;
    node
}

/// The keys of the focusable nodes of `view` (the tests').
pub fn focusable_keys(view: &View, out: &mut Vec<Key>) {
    if view.focusable {
        out.push(view.key);
    }
    for child in &view.children {
        focusable_keys(child, out);
    }
}
