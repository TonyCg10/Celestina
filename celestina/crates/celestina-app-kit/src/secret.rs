//! A password field of an app window, driven as the shell's polkit and
//! keyring prompts drive theirs: the app holds the [`Secret`] and the
//! toolkit's [`SecretField`] that edits it ([`SecretInput`]), the tree holds
//! only a focusable box keyed like it ([`secret_field`]), and the host hands
//! every key the box's focus receives to the field whole.
//!
//! What reaches the field is what `SecretField::handle` takes: typed
//! characters and Backspace edit, Enter on a non-empty secret submits and
//! Escape cancels; the input method's text, Ctrl+C, Ctrl+X and Ctrl+A do
//! nothing, a paste only reaches a [`SecretInput::pasting`] field, and the text such an event carried is wiped. The
//! keyboard leaving the window wipes the secret of the focused field.
#![forbid(unsafe_code)]

use celestina_ui::Plate;
use celestina_ui::{view, Key, Secret, SecretField, SecretFieldState, SecretKey, View};
use celestina_wayland::InputEvent;

/// The state of one password field, which the app owns and returns from
/// `celestina_app::App::secret` for its key: the secret typed so far and the
/// toolkit's field that edits it. It prints, copies and compares nothing.
pub struct SecretInput {
    key: Key,
    secret: Secret,
    field: SecretField,
    /// The keyboard leaving keeps the text ([`SecretInput::filled`]).
    keeps: bool,
}

impl SecretInput {
    /// An empty field shown by the node keyed `key`, which must be unique in
    /// the window.
    pub fn new(key: Key) -> SecretInput {
        SecretInput {
            key,
            secret: Secret::new(),
            field: SecretField::new(),
            keeps: false,
        }
    }

    /// A pasting field that starts with `text`, for a value being edited.
    /// The keyboard leaving does not wipe it: its owner keeps the value
    /// anyway. `None` when `text` does not fit a `Secret` or has a line break.
    pub fn filled(key: Key, text: &str) -> Option<SecretInput> {
        let mut input = SecretInput {
            keeps: true,
            ..SecretInput::pasting(key)
        };
        for c in text.chars() {
            input.secret.push(c).ok()?;
        }
        // An empty paste types nothing and brings the dots up to date.
        input.handle(InputEvent::Paste(String::new()));
        Some(input)
    }

    /// The content, written to `out` as it is.
    pub fn write_to(&self, out: &mut impl std::io::Write) -> std::io::Result<()> {
        self.secret.write_to(out)
    }

    /// [`SecretInput::new`] that also takes a paste (`SecretField::pasting`).
    pub fn pasting(key: Key) -> SecretInput {
        SecretInput {
            field: SecretField::pasting(),
            ..SecretInput::new(key)
        }
    }

    /// Whether Ctrl+V reaches this field.
    pub fn takes_paste(&self) -> bool {
        self.field.takes_paste()
    }

    /// An empty field of the same kind.
    fn emptied(&self) -> SecretField {
        if self.field.takes_paste() {
            SecretField::pasting()
        } else {
            SecretField::new()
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

    /// How many bytes the secret holds (not characters, not dots). It is the
    /// length, never the content: the field already shows how many dots it
    /// has, and an app that needs to accept only what its backend accepts
    /// (a Wi-Fi passphrase's 8 to 63 bytes) cannot know that from the
    /// toolkit's count, which stops at 20. A length is what a dialog's
    /// "Connect" must follow, so it is not behind the test feature.
    pub fn len(&self) -> usize {
        self.secret.len()
    }

    /// Whether every byte is an ASCII hexadecimal digit.
    pub fn is_ascii_hex(&self) -> bool {
        self.secret.is_ascii_hex()
    }

    /// Moves the secret out and leaves the field empty, as the prompts move
    /// their answer: the one copy goes to the caller.
    pub fn take(&mut self) -> Secret {
        self.field = self.emptied();
        std::mem::replace(&mut self.secret, Secret::new())
    }

    /// Wipes the secret and empties the field.
    pub fn clear(&mut self) {
        self.secret.clear();
        self.field = self.emptied();
    }

    /// Applies `ev`, which the field spends: see `SecretField::handle`.
    pub fn handle(&mut self, ev: InputEvent) -> SecretKey {
        if self.keeps && matches!(ev, InputEvent::FocusLost) {
            return SecretKey::Ignored;
        }
        self.field.handle(&mut self.secret, ev)
    }

    /// `handle` for an app's own tests, which type real keys into the field
    /// and send it `FocusLost` (feature `test-support`, never in a release).
    #[cfg(any(test, feature = "test-support"))]
    pub fn type_key(&mut self, ev: InputEvent) -> SecretKey {
        self.handle(ev)
    }
}

/// The bare node of the password field `input`: a focusable, interactive
/// row keyed like it, with no size, fill or content. The window's text field
/// look dresses it, drawing `input.state().dots()` dots inside; a click on
/// it gives it the focus.
pub fn secret_field(input: &SecretInput) -> View {
    view::row(input.key())
        .interactive()
        .focusable()
        .plate(Plate::Field)
}

/// Drops an event that may carry typed text, wiping the text: it goes
/// through a scratch field, which zeroes what it consumes, as the prompts
/// discard theirs.
pub fn discard(ev: InputEvent) {
    let _ = SecretInput::new(Key::STALE).handle(ev);
}

#[cfg(test)]
mod tests {
    use super::*;
    use celestina_wayland::Modifiers;

    fn key(c: char) -> InputEvent {
        InputEvent::Key {
            keysym: u32::from(c),
            code: 0,
            utf8: Some(c.to_string()),
            modifiers: Modifiers::default(),
            pressed: true,
            serial: 0,
        }
    }

    #[test]
    fn a_filled_field_shows_its_dots_and_keeps_them_when_the_keyboard_leaves() {
        let at = Key::named("secret-filled");
        let mut input = SecretInput::filled(at, "ab\u{f1}").expect("fits");
        assert_eq!(input.state().dots(), 3);
        input.type_key(InputEvent::FocusLost);
        input.type_key(key('d'));
        let mut out = Vec::new();
        input.write_to(&mut out).expect("in memory");
        assert_eq!(out, "ab\u{f1}d".as_bytes());
        assert!(SecretInput::filled(at, "a\nb").is_none());
        assert!(SecretInput::filled(at, &"x".repeat(600)).is_none());
    }

    #[test]
    fn len_counts_bytes_and_hex_is_checked_and_focus_loss_empties_it() {
        let mut input = SecretInput::new(Key::named("secret-test"));
        for c in "a\u{f1}".chars() {
            input.type_key(key(c));
        }
        assert_eq!((input.len(), input.is_ascii_hex()), (3, false));
        input.clear();
        for c in "09aF".chars() {
            input.type_key(key(c));
        }
        assert_eq!((input.len(), input.is_ascii_hex()), (4, true));
        input.type_key(InputEvent::FocusLost);
        assert!(input.is_empty());
    }
}
