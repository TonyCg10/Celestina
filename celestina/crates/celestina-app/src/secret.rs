//! A password field of an app window, driven as the shell's polkit and
//! keyring prompts drive theirs: the app holds the [`Secret`] and the
//! toolkit's [`SecretField`] that edits it ([`SecretInput`]), the tree holds
//! only a focusable box keyed like it ([`secret_field`]), and the host hands
//! every key the box's focus receives to the field whole.
//!
//! What reaches the field is what `SecretField::handle` takes: typed
//! characters and Backspace edit, Enter on a non-empty secret submits and
//! Escape cancels; a paste, the input method's text, Ctrl+C, Ctrl+X and
//! Ctrl+A do nothing, and the text such an event carried is wiped. The
//! keyboard leaving the window wipes the secret of the focused field.
#![forbid(unsafe_code)]

use celestina_ui::{view, Key, Secret, SecretField, SecretFieldState, SecretKey, View};
use celestina_wayland::InputEvent;

/// The state of one password field, which the app owns and returns from
/// [`crate::App::secret`] for its key: the secret typed so far and the
/// toolkit's field that edits it. It prints, copies and compares nothing.
pub struct SecretInput {
    key: Key,
    secret: Secret,
    field: SecretField,
}

impl SecretInput {
    /// An empty field shown by the node keyed `key`, which must be unique in
    /// the window.
    pub fn new(key: Key) -> SecretInput {
        SecretInput {
            key,
            secret: Secret::new(),
            field: SecretField::new(),
        }
    }

    /// The key of the node that shows the field.
    pub fn key(&self) -> Key {
        self.key
    }

    /// What the field shows: whether something was typed, and how many dots.
    pub fn state(&self) -> SecretFieldState {
        self.field.state()
    }

    /// Whether nothing was typed.
    pub fn is_empty(&self) -> bool {
        self.secret.is_empty()
    }

    /// Moves the secret out and leaves the field empty, as the prompts move
    /// their answer: the one copy goes to the caller.
    pub fn take(&mut self) -> Secret {
        self.field = SecretField::new();
        std::mem::replace(&mut self.secret, Secret::new())
    }

    /// Wipes the secret and empties the field.
    pub fn clear(&mut self) {
        self.secret.clear();
        self.field = SecretField::new();
    }

    /// Applies `ev`, which the field spends: see `SecretField::handle`.
    pub(crate) fn handle(&mut self, ev: InputEvent) -> SecretKey {
        self.field.handle(&mut self.secret, ev)
    }
}

/// The bare node of the password field `input`: a focusable, interactive
/// row keyed like it, with no size, fill or content. The window's text field
/// look dresses it, drawing `input.state().dots()` dots inside; a click on
/// it gives it the focus.
pub fn secret_field(input: &SecretInput) -> View {
    view::row(input.key()).interactive().focusable()
}

/// Drops an event that may carry typed text, wiping the text: it goes
/// through a scratch field, which zeroes what it consumes, as the prompts
/// discard theirs.
pub(crate) fn discard(ev: InputEvent) {
    let _ = SecretInput::new(Key::STALE).handle(ev);
}
